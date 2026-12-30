package com.moon.player

import android.content.ContentUris
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.ConcurrentHashMap

data class Song(
    val uri: String,
    val title: String,
    val artist: String,
    val album: String,
    val durationMs: Long,
    val fav: Boolean = false,
    val path: String = "",
)

data class LyricLine(val timeMs: Long, val text: String)

data class Playlist(val id: String, val name: String, val uris: List<String>)

fun Song.toMediaItem(): MediaItem = MediaItem.Builder()
    .setMediaId(uri)
    .setUri(Uri.parse(uri))
    .setMediaMetadata(
        MediaMetadata.Builder().setTitle(title).setArtist(artist).setAlbumTitle(album).build()
    )
    .build()

fun sortAndFilterSongs(
    list: List<Song>,
    plays: Map<String, Int>,
    query: String,
    mode: Int,
    desc: Boolean,
    folderView: Boolean,
): List<Song> = MoonCore.sortAndFilter(list, plays, query, mode, desc, folderView)

fun parseLrc(raw: String): List<LyricLine> = MoonCore.parseLrc(raw)

fun clock(ms: Long): String {
    val sec = (ms / 1000).coerceAtLeast(0)
    return "%d:%02d".format(sec / 60, sec % 60)
}

@OptIn(ExperimentalCoroutinesApi::class)
object Library {
    private val ioScope = CoroutineScope(SupervisorJob() + Dispatchers.IO.limitedParallelism(1))
    @Volatile private var playsCache: ConcurrentHashMap<String, Int>? = null

    private fun prefs(ctx: Context) = ctx.getSharedPreferences("moon_library", Context.MODE_PRIVATE)

    fun load(ctx: Context): List<Song> = try {
        val arr = JSONArray(prefs(ctx).getString("songs", "[]"))
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            Song(
                o.getString("uri"),
                o.optString("title", "Unknown track"),
                o.optString("artist", "Unknown artist"),
                o.optString("album", ""),
                o.optLong("dur", 0L),
                o.optBoolean("fav", false),
                o.optString("path", ""),
            )
        }
    } catch (_: Exception) {
        emptyList()
    }

    fun saveAsync(ctx: Context, songs: List<Song>) {
        val app = ctx.applicationContext
        val snapshot = songs.toList()
        ioScope.launch {
            val arr = JSONArray()
            snapshot.forEach {
                arr.put(
                    JSONObject()
                        .put("uri", it.uri).put("title", it.title).put("artist", it.artist)
                        .put("album", it.album).put("dur", it.durationMs).put("fav", it.fav).put("path", it.path)
                )
            }
            prefs(app).edit().putString("songs", arr.toString()).apply()
        }
    }

    private fun fileName(ctx: Context, uri: Uri): String {
        var name: String? = null
        try {
            ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) name = c.getString(0)
            }
        } catch (_: Exception) {
        }
        val n = name ?: uri.lastPathSegment?.substringAfterLast('/') ?: "Unknown track"
        return n.substringBeforeLast('.').replace('_', ' ')
    }

    private fun safPath(ctx: Context, uri: Uri): String {
        return try {
            val docId = if (DocumentsContract.isDocumentUri(ctx, uri)) {
                DocumentsContract.getDocumentId(uri)
            } else {
                uri.lastPathSegment ?: ""
            }
            val cleaned = docId.substringAfter(':', docId).trimStart('/')
            if (cleaned.contains('/')) cleaned else ""
        } catch (_: Exception) {
            val seg = uri.lastPathSegment ?: ""
            val cleaned = seg.substringAfter(':', seg).trimStart('/')
            if (cleaned.contains('/')) cleaned else ""
        }
    }

    fun read(ctx: Context, uri: Uri, pathHint: String = ""): Song {
        var title: String? = null
        var artist: String? = null
        var album: String? = null
        var dur = 0L
        val r = MediaMetadataRetriever()
        try {
            r.setDataSource(ctx, uri)
            title = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)
            artist = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)
            album = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)
            dur = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
        } catch (_: Exception) {
        } finally {
            try { r.release() } catch (_: Exception) {}
        }
        val t: String = title?.takeIf { it.isNotBlank() } ?: fileName(ctx, uri)
        val a: String = artist?.takeIf { it.isNotBlank() } ?: "Unknown artist"
        val resolvedPath = pathHint.ifBlank { safPath(ctx, uri) }
        return Song(uri.toString(), t, a, album ?: "", dur, false, resolvedPath)
    }

    fun art(ctx: Context, uri: String): ByteArray? {
        val r = MediaMetadataRetriever()
        return try {
            r.setDataSource(ctx, Uri.parse(uri))
            val raw = r.embeddedPicture ?: return null
            val bmp = BitmapFactory.decodeByteArray(raw, 0, raw.size) ?: return null
            val scale = 512f / maxOf(bmp.width, bmp.height)
            val small = if (scale < 1f) {
                Bitmap.createScaledBitmap(
                    bmp,
                    (bmp.width * scale).toInt().coerceAtLeast(1),
                    (bmp.height * scale).toInt().coerceAtLeast(1),
                    true
                )
            } else bmp
            val out = ByteArrayOutputStream()
            small.compress(Bitmap.CompressFormat.JPEG, 88, out)
            out.toByteArray()
        } catch (_: Throwable) {
            null
        } finally {
            try { r.release() } catch (_: Exception) {}
        }
    }

    private fun lyricFile(ctx: Context, uri: String): File {
        val dir = File(ctx.filesDir, "lyrics")
        dir.mkdirs()
        return File(dir, MoonCore.lyricKey(uri) + ".lrc")
    }

    fun loadLyrics(ctx: Context, uri: String): List<LyricLine> {
        val f = lyricFile(ctx, uri)
        return if (f.exists()) parseLrc(f.readText()) else emptyList()
    }

    fun saveLyrics(ctx: Context, uri: String, text: String) = lyricFile(ctx, uri).writeText(text)

    fun deleteLyrics(ctx: Context, uri: String) {
        lyricFile(ctx, uri).delete()
    }

    @Suppress("DEPRECATION")
    fun scanDevice(ctx: Context, minMs: Long, hidden: Set<String>): List<Song> {
        val out = mutableListOf<Song>()
        val useRelative = Build.VERSION.SDK_INT >= 29
        val volume = if (useRelative) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)
        } else {
            MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
        }
        val pathCol = if (useRelative) MediaStore.Audio.Media.RELATIVE_PATH else MediaStore.Audio.Media.DATA
        val proj = arrayOf(
            MediaStore.Audio.Media._ID,
            MediaStore.Audio.Media.TITLE,
            MediaStore.Audio.Media.ARTIST,
            MediaStore.Audio.Media.ALBUM,
            MediaStore.Audio.Media.DURATION,
            pathCol,
            MediaStore.Audio.Media.DISPLAY_NAME,
        )
        val sel = MediaStore.Audio.Media.IS_MUSIC + " != 0 AND " + MediaStore.Audio.Media.DURATION + " >= ?"
        try {
            ctx.contentResolver.query(
                volume, proj, sel, arrayOf(minMs.toString()),
                MediaStore.Audio.Media.DATE_ADDED + " DESC"
            )?.use { c ->
                while (c.moveToNext()) {
                    val id = c.getLong(0)
                    val uri = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id).toString()
                    if (uri in hidden) continue
                    val name = c.getString(6) ?: ""
                    val title = c.getString(1)?.takeIf { it.isNotBlank() }
                        ?: name.substringBeforeLast('.').ifBlank { "Unknown track" }
                    val artistRaw = c.getString(2)
                    val artist = if (artistRaw.isNullOrBlank() || artistRaw == "<unknown>") "Unknown artist" else artistRaw
                    val rawPath = c.getString(5) ?: ""
                    val path = if (useRelative) {
                        val dir = rawPath.trimEnd('/')
                        if (dir.isNotEmpty() && name.isNotEmpty()) "$dir/$name" else rawPath
                    } else {
                        rawPath
                    }
                    out.add(Song(uri, title, artist, c.getString(3) ?: "", c.getLong(4), false, path))
                }
            }
        } catch (_: Exception) {
        }
        return out
    }

    fun merge(existing: List<Song>, scanned: List<Song>): List<Song> {
        if (scanned.isEmpty()) return existing
        val favs = existing.filter { it.fav }.map { it.uri }.toSet()
        val keys = scanned.map { it.title.lowercase() to it.durationMs }.toSet()
        val fresh = scanned.map { if (it.uri in favs) it.copy(fav = true) else it }
        val others = existing.filter {
            !it.uri.startsWith("content://media/") && (it.title.lowercase() to it.durationMs) !in keys
        }
        return fresh + others
    }

    fun loadHidden(ctx: Context): Set<String> = try {
        val arr = JSONArray(prefs(ctx).getString("hidden", "[]"))
        List(arr.length()) { arr.getString(it) }.toSet()
    } catch (_: Exception) {
        emptySet()
    }

    fun saveHiddenAsync(ctx: Context, hidden: Set<String>) {
        val app = ctx.applicationContext
        val list = hidden.toList()
        ioScope.launch {
            prefs(app).edit().putString("hidden", JSONArray(list).toString()).apply()
        }
    }

    fun dominantColor(bmp: Bitmap): Int = MoonCore.dominantColor(bmp)

    // ----- play counts (in-memory cache + async IO flush) -----
    fun loadPlays(ctx: Context): Map<String, Int> {
        playsCache?.let { return HashMap(it) }
        val map = ConcurrentHashMap<String, Int>()
        try {
            val o = JSONObject(prefs(ctx).getString("plays", "{}"))
            o.keys().forEach { k -> map[k] = o.getInt(k) }
        } catch (_: Exception) {
        }
        playsCache = map
        return HashMap(map)
    }

    fun incPlayAsync(ctx: Context, uri: String) {
        val app = ctx.applicationContext
        val map = playsCache ?: ConcurrentHashMap<String, Int>().also {
            loadPlays(app).forEach { (k, v) -> it[k] = v }
            playsCache = it
        }
        map[uri] = (map[uri] ?: 0) + 1
        val snapshot = HashMap(map)
        ioScope.launch {
            val o = JSONObject()
            for ((k, v) in snapshot) o.put(k, v)
            prefs(app).edit().putString("plays", o.toString()).apply()
        }
    }

    // ----- last queue persistence (for MoonWidget cold-start) -----
    fun saveLastQueueAsync(ctx: Context, queue: List<Song>, index: Int) {
        val app = ctx.applicationContext
        val uris = queue.map { it.uri }
        val cur = queue.getOrNull(index)
        ioScope.launch {
            val ed = prefs(app).edit()
                .putString("last_queue", JSONArray(uris).toString())
                .putInt("last_queue_idx", index)
            if (cur != null) {
                ed.putString("last_title", cur.title).putString("last_artist", cur.artist)
            }
            ed.apply()
        }
    }

    fun saveLastIndex(ctx: Context, index: Int, item: MediaItem?) {
        val app = ctx.applicationContext
        val title = item?.mediaMetadata?.title?.toString()
        val artist = item?.mediaMetadata?.artist?.toString()
        ioScope.launch {
            val ed = prefs(app).edit().putInt("last_queue_idx", index)
            if (title != null) ed.putString("last_title", title)
            if (artist != null) ed.putString("last_artist", artist)
            ed.apply()
        }
    }

    fun loadLastQueue(ctx: Context): Pair<List<Song>, Int> {
        val all = load(ctx).associateBy { it.uri }
        val uris = try {
            val arr = JSONArray(prefs(ctx).getString("last_queue", "[]"))
            List(arr.length()) { arr.getString(it) }
        } catch (_: Exception) {
            emptyList()
        }
        val songs = uris.mapNotNull { all[it] }
        val idx = prefs(ctx).getInt("last_queue_idx", 0)
        return songs to idx
    }

    fun loadLastTrackInfo(ctx: Context): Pair<String?, String?> {
        val sp = prefs(ctx)
        return sp.getString("last_title", null) to sp.getString("last_artist", null)
    }

    // ----- custom wallpaper -----
    fun loadWallpaper(ctx: Context, name: String = "wallpaper.jpg"): ImageBitmap? {
        val f = File(ctx.filesDir, name)
        if (!f.exists()) return null
        return try { BitmapFactory.decodeFile(f.path)?.asImageBitmap() } catch (_: Throwable) { null }
    }

    fun promoteDraftWallpaper(ctx: Context) {
        val pairs = listOf("wallpaper_draft.jpg" to "wallpaper.jpg", "wallpaper_src_draft.jpg" to "wallpaper_src.jpg")
        for ((from, to) in pairs) {
            val f = File(ctx.filesDir, from)
            if (f.exists()) f.copyTo(File(ctx.filesDir, to), overwrite = true)
        }
    }

    fun clearDraftWallpaper(ctx: Context) {
        File(ctx.filesDir, "wallpaper_draft.jpg").delete()
        File(ctx.filesDir, "wallpaper_src_draft.jpg").delete()
    }

    fun decodeSampled(ctx: Context, uri: Uri, maxSide: Int): Bitmap? {
        try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            ctx.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
            var sample = 1
            while (maxOf(bounds.outWidth, bounds.outHeight) / sample > maxSide) sample *= 2
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            val bmp = ctx.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) }
                ?: return null
            val orientation = try {
                ctx.contentResolver.openInputStream(uri)?.use {
                    ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
                } ?: ExifInterface.ORIENTATION_NORMAL
            } catch (_: Throwable) {
                ExifInterface.ORIENTATION_NORMAL
            }
            val deg = when (orientation) {
                ExifInterface.ORIENTATION_ROTATE_90 -> 90f
                ExifInterface.ORIENTATION_ROTATE_180 -> 180f
                ExifInterface.ORIENTATION_ROTATE_270 -> 270f
                else -> 0f
            }
            return if (deg != 0f) {
                Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, Matrix().apply { postRotate(deg) }, true)
            } else bmp
        } catch (_: Throwable) {
            return null
        }
    }

    fun saveBitmap(ctx: Context, bmp: Bitmap, name: String) {
        File(ctx.filesDir, name).outputStream().use { bmp.compress(Bitmap.CompressFormat.JPEG, 90, it) }
    }

    fun loadBitmap(ctx: Context, name: String): Bitmap? {
        val f = File(ctx.filesDir, name)
        if (!f.exists()) return null
        return try { BitmapFactory.decodeFile(f.path) } catch (_: Throwable) { null }
    }

    fun cropAndSave(ctx: Context, src: Bitmap, x: Int, y: Int, w: Int, h: Int, name: String): Boolean {
        try {
            val cx = x.coerceIn(0, src.width - 1)
            val cy = y.coerceIn(0, src.height - 1)
            val cw = w.coerceIn(1, src.width - cx)
            val ch = h.coerceIn(1, src.height - cy)
            var out = Bitmap.createBitmap(src, cx, cy, cw, ch)
            val longSide = maxOf(out.width, out.height)
            if (longSide > 1800) {
                val sc = 1800f / longSide
                out = Bitmap.createScaledBitmap(
                    out, (out.width * sc).toInt().coerceAtLeast(1), (out.height * sc).toInt().coerceAtLeast(1), true
                )
            }
            saveBitmap(ctx, out, name)
            return true
        } catch (_: Throwable) {
            return false
        }
    }

    // ----- playlists -----
    fun loadPlaylists(ctx: Context): List<Playlist> = try {
        val arr = JSONArray(prefs(ctx).getString("playlists", "[]"))
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            val u = o.optJSONArray("uris") ?: JSONArray()
            Playlist(o.getString("id"), o.optString("name", "Playlist"), List(u.length()) { j -> u.getString(j) })
        }
    } catch (_: Exception) {
        emptyList()
    }

    fun savePlaylistsAsync(ctx: Context, list: List<Playlist>) {
        val app = ctx.applicationContext
        val snapshot = list.toList()
        ioScope.launch {
            val arr = JSONArray()
            snapshot.forEach { pl ->
                val u = JSONArray()
                pl.uris.forEach { u.put(it) }
                arr.put(JSONObject().put("id", pl.id).put("name", pl.name).put("uris", u))
            }
            prefs(app).edit().putString("playlists", arr.toString()).apply()
        }
    }

    // ----- music folders -----
    fun loadFolders(ctx: Context): List<String> = try {
        val arr = JSONArray(prefs(ctx).getString("folders", "[]"))
        List(arr.length()) { arr.getString(it) }
    } catch (_: Exception) {
        emptyList()
    }

    fun saveFoldersAsync(ctx: Context, list: List<String>) {
        val app = ctx.applicationContext
        val snapshot = list.toList()
        ioScope.launch {
            prefs(app).edit().putString("folders", JSONArray(snapshot).toString()).apply()
        }
    }

    /** Recursively finds audio files + relative paths inside a SAF tree URI. */
    fun scanTree(ctx: Context, treeUri: Uri): List<Pair<Uri, String>> {
        val out = mutableListOf<Pair<Uri, String>>()
        val rootName = (DocumentsContract.getTreeDocumentId(treeUri).substringAfter(':', "")).trim('/')
        fun walk(docId: String, relDir: String, depth: Int) {
            if (depth > 10) return
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId)
            try {
                ctx.contentResolver.query(
                    children,
                    arrayOf(
                        DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                        DocumentsContract.Document.COLUMN_MIME_TYPE,
                        DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                    ),
                    null, null, null
                )?.use { c ->
                    while (c.moveToNext()) {
                        val id = c.getString(0)
                        val mime = c.getString(1) ?: ""
                        val name = c.getString(2) ?: ""
                        val full = if (relDir.isEmpty()) name else "$relDir/$name"
                        if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                            walk(id, full, depth + 1)
                        } else if (mime.startsWith("audio/") || mime == "application/ogg") {
                            out.add(DocumentsContract.buildDocumentUriUsingTree(treeUri, id) to full)
                        }
                    }
                }
            } catch (_: Exception) {
            }
        }
        try {
            walk(DocumentsContract.getTreeDocumentId(treeUri), rootName, 0)
        } catch (_: Exception) {
        }
        return out
    }
}
