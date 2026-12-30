package com.moon.player

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Equalizer
import androidx.compose.material.icons.filled.Forward10
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Palette as PaletteIcon
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Replay10
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Subject
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val player = PlayerHolder.get(this)
        val settings = AppSettings(this)
        if (player.mediaItemCount == 0) {
            player.shuffleModeEnabled = settings.shuffle
            player.repeatMode = settings.repeat
            player.setPlaybackSpeed(settings.speed)
        }
        PlayerHolder.fadeMs = settings.fadeSec * 1000L
        PlayerHolder.setEffects(settings.eqPreset, settings.bass)
        if (settings.reactive == 1 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        ) PlayerHolder.setVisualizer(true)
        setContent { MoonApp(settings, player) }
    }

    override fun onStart() {
        super.onStart()
        PlayerHolder.vizVisible = true
    }

    override fun onStop() {
        PlayerHolder.vizVisible = false
        super.onStop()
    }
}

class PlayerUi(private val p: ExoPlayer) : Player.Listener {
    var mediaId by mutableStateOf<String?>(p.currentMediaItem?.mediaId)
    var playing by mutableStateOf(p.isPlaying)
    var shuffle by mutableStateOf(p.shuffleModeEnabled)
    var repeat by mutableIntStateOf(p.repeatMode)
    var speed by mutableFloatStateOf(p.playbackParameters.speed)
    var ended by mutableStateOf(p.playbackState == Player.STATE_ENDED)

    init { p.addListener(this) }

    override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) { mediaId = mediaItem?.mediaId }
    override fun onIsPlayingChanged(isPlaying: Boolean) { playing = isPlaying }
    override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) { shuffle = shuffleModeEnabled }
    override fun onRepeatModeChanged(repeatMode: Int) { repeat = repeatMode }
    override fun onPlaybackParametersChanged(playbackParameters: PlaybackParameters) { speed = playbackParameters.speed }
    override fun onPlaybackStateChanged(playbackState: Int) { ended = playbackState == Player.STATE_ENDED }
    fun dispose() { p.removeListener(this) }
}

private enum class Sheet { None, Settings, Sound, Sleep, Lyrics }

private fun folderOf(s: Song): String = s.path.substringBeforeLast('/', "")

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class, ExperimentalFoundationApi::class)
@Composable
fun MoonApp(settings: AppSettings, player: ExoPlayer) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var view by remember { mutableStateOf("all") }
    var songColor by remember { mutableStateOf<Color?>(null) }
    val page = when {
        view == "fav" -> 1
        view.startsWith("pl:") -> 2
        view.startsWith("dir:") -> 3
        else -> 0
    }
    val pal = animatedPalette(buildPalette(settings, songColor, page))
    SideEffect { MotionConfig.spec = motionFor(settings.motion) }
    val act = ctx as ComponentActivity

    LaunchedEffect(pal.light) {
        val t = android.graphics.Color.TRANSPARENT
        val style = if (pal.light) SystemBarStyle.light(t, t) else SystemBarStyle.dark(t)
        act.enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
    }

    var songs by remember { mutableStateOf(Library.load(ctx)) }
    var query by remember { mutableStateOf("") }
    var playlists by remember { mutableStateOf(Library.loadPlaylists(ctx)) }
    var nameDialog by remember { mutableStateOf<String?>(null) }
    var nameText by remember { mutableStateOf("") }
    var addTo by remember { mutableStateOf<String?>(null) }
    var scanStatus by remember { mutableStateOf("") }
    var wallImage by remember { mutableStateOf<ImageBitmap?>(null) }
    var customizing by remember { mutableStateOf(false) }
    var draftPhoto by remember { mutableStateOf<ImageBitmap?>(null) }
    var photoChanged by remember { mutableStateOf(false) }
    val draft = remember(customizing) { AppSettings(ctx, false) }
    var folders by remember { mutableStateOf(Library.loadFolders(ctx)) }
    var plays by remember { mutableStateOf(Library.loadPlays(ctx)) }
    var sortMenu by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var toast by remember { mutableStateOf("") }
    var toastOn by remember { mutableStateOf(false) }
    val seenRows = remember { mutableSetOf<String>() }
    var sheet by remember { mutableStateOf(Sheet.None) }
    var pos by remember { mutableLongStateOf(0L) }
    var dur by remember { mutableLongStateOf(0L) }
    var drag by remember { mutableStateOf<Float?>(null) }
    var art by remember { mutableStateOf<ImageBitmap?>(null) }
    var lyrics by remember { mutableStateOf<List<LyricLine>>(emptyList()) }
    var menuFor by remember { mutableStateOf<String?>(null) }

    val ui = remember { PlayerUi(player) }
    DisposableEffect(Unit) { onDispose { ui.dispose() } }
    LaunchedEffect(ui.mediaId) {
        plays = Library.loadPlays(ctx)
        delay(17_000)
        plays = Library.loadPlays(ctx)
    }

    val current = songs.firstOrNull { it.uri == ui.mediaId }

    val currentPlaylist = playlists.firstOrNull { "pl:" + it.id == view }
    val visible = remember(songs, query, view, playlists, settings.sort, settings.sortDesc, plays) {
        val byUri = songs.associateBy { it.uri }
        val base = when {
            view == "fav" -> songs.filter { it.fav }
            view.startsWith("dir:") -> songs.filter { folderOf(it) == view.removePrefix("dir:") }
            view.startsWith("pl:") ->
                (playlists.firstOrNull { "pl:" + it.id == view }?.uris ?: emptyList()).mapNotNull { byUri[it] }
            else -> songs
        }
        sortAndFilterSongs(base, plays, query, settings.sort, settings.sortDesc == 1, view.startsWith("dir:"))
    }

    val folderList = remember(songs) {
        val groups = songs.filter { it.path.isNotEmpty() }.groupBy { folderOf(it) }
        val names = groups.keys.associateWith { it.substringAfterLast('/') }
        val dupes = names.values.groupingBy { it }.eachCount().filter { it.value > 1 }.keys
        groups.map { (dir, list) ->
            val n = names.getValue(dir)
            val label = if (n in dupes) dir.substringBeforeLast('/', "").substringAfterLast('/') + "/" + n else n
            Triple(dir, label.ifBlank { "Storage" }, list.size)
        }.sortedBy { it.second.lowercase() }
    }

    LaunchedEffect(player, ui.playing) {
        pos = player.currentPosition.coerceAtLeast(0)
        dur = player.duration.takeIf { it > 0 } ?: 0L
        while (ui.playing) {
            pos = player.currentPosition.coerceAtLeast(0)
            dur = player.duration.takeIf { it > 0 } ?: 0L
            delay(250)
        }
    }

    LaunchedEffect(current?.uri) {
        art = null
        lyrics = emptyList()
        val s = current ?: run { songColor = null; return@LaunchedEffect }
        lyrics = withContext(Dispatchers.IO) { Library.loadLyrics(ctx, s.uri) }
        val bytes = withContext(Dispatchers.IO) { Library.art(ctx, s.uri) } ?: run { songColor = null; return@LaunchedEffect }
        val decoded = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
        art = decoded?.asImageBitmap()
        songColor = if (decoded != null) Color(withContext(Dispatchers.Default) { Library.dominantColor(decoded) }) else null
        val cur = player.currentMediaItem
        if (cur != null && cur.mediaId == s.uri && cur.mediaMetadata.artworkData == null) {
            val meta = cur.mediaMetadata.buildUpon()
                .setArtworkData(bytes, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
                .build()
            player.replaceMediaItem(player.currentMediaItemIndex, cur.buildUpon().setMediaMetadata(meta).build())
        }
    }

    fun persist(list: List<Song>) {
        songs = list
        Library.saveAsync(ctx, list)
    }

    fun persistPl(list: List<Playlist>) {
        playlists = list
        Library.savePlaylistsAsync(ctx, list)
    }

    fun scanFolders(list: List<Uri>) {
        if (list.isEmpty()) return
        scope.launch {
            scanStatus = "Scanning folders…"
            scanning = true
            val found = withContext(Dispatchers.IO) { list.flatMap { Library.scanTree(ctx, it) } }
            val known = songs.map { it.uri }.toSet()
            val fresh = found.filter { it.first.toString() !in known }.distinctBy { it.first.toString() }
            val added = withContext(Dispatchers.IO) { fresh.map { (u, p) -> Library.read(ctx, u, p) } }
            persist(songs + added)
            scanStatus = "Found ${found.size} audio files, added ${added.size} new"
            scanning = false
        }
    }

    fun startQueue(queue: List<Song>, index: Int) {
        if (queue.isEmpty()) return
        val safeIdx = index.coerceIn(0, queue.lastIndex)
        player.setMediaItems(queue.map { it.toMediaItem() }, safeIdx, 0L)
        player.prepare()
        player.play()
        Library.saveLastQueueAsync(ctx, queue, safeIdx)
        PlaybackService.start(ctx)
    }

    fun play(index: Int) {
        val item = visible.getOrNull(index) ?: return
        if (item.uri == ui.mediaId) {
            if (player.isPlaying) player.pause() else { player.play(); PlaybackService.start(ctx) }
            return
        }
        val queue = if (view == "all" && settings.folderSep == 1 && item.path.isNotEmpty()) {
            val same = visible.filter { folderOf(it) == folderOf(item) }
            if (settings.sort == 0) sortAndFilterSongs(same, plays, "", 0, settings.sortDesc == 1, true) else same
        } else visible
        startQueue(queue, queue.indexOfFirst { it.uri == item.uri })
    }

    fun remove(s: Song) {
        for (i in player.mediaItemCount - 1 downTo 0) {
            if (player.getMediaItemAt(i).mediaId == s.uri) player.removeMediaItem(i)
        }
        Library.deleteLyrics(ctx, s.uri)
        if (s.uri.startsWith("content://media/")) Library.saveHiddenAsync(ctx, Library.loadHidden(ctx) + s.uri)
        persistPl(playlists.map { it.copy(uris = it.uris - s.uri) })
        persist(songs.filter { it.uri != s.uri })
    }

    val notifPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }

    val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            try {
                ctx.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } catch (_: Exception) {
            }
            val list = (folders + uri.toString()).distinct()
            folders = list
            Library.saveFoldersAsync(ctx, list)
            scanFolders(listOf(uri))
        }
    }

    val micPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        settings.update("reactive", if (granted) 1 else 0)
        PlayerHolder.setVisualizer(granted)
    }

    fun setReactive(on: Boolean) {
        if (!on) {
            settings.update("reactive", 0)
            PlayerHolder.setVisualizer(false)
        } else if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
            settings.update("reactive", 1)
            PlayerHolder.setVisualizer(true)
        } else {
            micPerm.launch(Manifest.permission.RECORD_AUDIO)
        }
    }

    var cropSource by remember { mutableStateOf<Bitmap?>(null) }

    val wallPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            val bmp = withContext(Dispatchers.IO) {
                Library.decodeSampled(ctx, uri, 2400)?.also { Library.saveBitmap(ctx, it, "wallpaper_src_draft.jpg") }
            }
            if (bmp != null) cropSource = bmp
        }
    }

    fun recrop() {
        scope.launch {
            val bmp = withContext(Dispatchers.IO) {
                Library.loadBitmap(ctx, "wallpaper_src_draft.jpg") ?: Library.loadBitmap(ctx, "wallpaper_src.jpg")
            }
            if (bmp != null) cropSource = bmp else wallPicker.launch(arrayOf("image/*"))
        }
    }

    fun finishCrop(x: Int, y: Int, w: Int, h: Int) {
        val src = cropSource ?: return
        scope.launch {
            val ok = withContext(Dispatchers.IO) { Library.cropAndSave(ctx, src, x, y, w, h, "wallpaper_draft.jpg") }
            if (ok) {
                draftPhoto = withContext(Dispatchers.IO) { Library.loadWallpaper(ctx, "wallpaper_draft.jpg") }
                photoChanged = true
                draft.update("walltype", 1)
            }
            cropSource = null
        }
    }

    LaunchedEffect(customizing) {
        if (customizing) {
            photoChanged = false
            withContext(Dispatchers.IO) { Library.clearDraftWallpaper(ctx) }
            draftPhoto = wallImage ?: withContext(Dispatchers.IO) { Library.loadWallpaper(ctx) }
        }
    }

    fun applyCustomize() {
        scope.launch {
            if (photoChanged) withContext(Dispatchers.IO) { Library.promoteDraftWallpaper(ctx) }
            if (draftPhoto != null) wallImage = draftPhoto
            settings.applyFrom(draft)
            customizing = false
        }
    }

    LaunchedEffect(settings.wallType) {
        if (settings.wallType == 1 && wallImage == null) {
            wallImage = withContext(Dispatchers.IO) { Library.loadWallpaper(ctx) }
        }
    }

    val audioPermission = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO else Manifest.permission.READ_EXTERNAL_STORAGE

    fun hasAudioPerm(): Boolean =
        ContextCompat.checkSelfPermission(ctx, audioPermission) == PackageManager.PERMISSION_GRANTED

    fun scanDevice() {
        scope.launch {
            scanStatus = "Scanning your device…"
            scanning = true
            val found = withContext(Dispatchers.IO) {
                Library.scanDevice(ctx, settings.minLenSec * 1000L, Library.loadHidden(ctx))
            }
            persist(Library.merge(songs, found))
            scanStatus = "Found ${found.size} songs on this device"
            scanning = false
        }
    }

    val permLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { _ ->
        if (hasAudioPerm()) {
            scanDevice()
        } else {
            scanStatus = "Allow access to your music so Moon can find songs automatically."
        }
    }

    fun requestScan() {
        if (hasAudioPerm()) scanDevice() else permLauncher.launch(arrayOf(audioPermission))
    }

    LaunchedEffect(Unit) {
        val need = mutableListOf<String>()
        if (!hasAudioPerm()) need.add(audioPermission)
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) need.add(Manifest.permission.POST_NOTIFICATIONS)
        if (need.isEmpty()) scanDevice() else permLauncher.launch(need.toTypedArray())
    }

    val audioPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) scope.launch {
            val added = withContext(Dispatchers.IO) {
                uris.map { u ->
                    try {
                        ctx.contentResolver.takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    } catch (_: Exception) {
                    }
                    Library.read(ctx, u)
                }
            }
            val known = songs.map { it.uri }.toSet()
            persist(songs + added.filter { it.uri !in known }.distinctBy { it.uri })
        }
    }

    val lrcPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val s = current
        if (uri != null && s != null) scope.launch {
            val text = withContext(Dispatchers.IO) {
                try {
                    ctx.contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() }
                } catch (_: Exception) {
                    null
                }
            }
            if (text != null) {
                withContext(Dispatchers.IO) { Library.saveLyrics(ctx, s.uri, text) }
                lyrics = parseLrc(text)
            }
        }
    }

    fun addMusic() {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notifPerm.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        audioPicker.launch(arrayOf("audio/*"))
    }

    fun togglePlay() {
        if (player.mediaItemCount == 0) {
            if (visible.isNotEmpty()) play(0) else addMusic()
        } else if (player.isPlaying) {
            player.pause()
        } else {
            player.play()
            PlaybackService.start(ctx)
        }
    }

    val navBottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val listState = rememberLazyListState()
    val scrollShade = remember {
        derivedStateOf {
            if (listState.firstVisibleItemIndex > 0) 1f
            else (listState.firstVisibleItemScrollOffset / 500f).coerceIn(0f, 1f)
        }
    }
    val spin = rememberSpin(ui.playing, settings.spin == 1)

    val arc = remember { Animatable(1f) }
    LaunchedEffect(ui.mediaId) {
        arc.snapTo(0f)
        arc.animateTo(1f, spring(dampingRatio = 0.62f, stiffness = Spring.StiffnessLow))
    }
    val peak = remember { Animatable(0f) }
    LaunchedEffect(ui.mediaId) {
        peak.snapTo(1f)
        peak.animateTo(0f, tween(900, easing = Motion.EaseOut))
    }
    LaunchedEffect(ui.ended) {
        if (ui.ended) {
            toast = "That's the end of the queue  ·  tap play to start again"
            toastOn = true
        }
    }
    LaunchedEffect(PlayerHolder.sleepEnded) {
        if (PlayerHolder.sleepEnded > 0) {
            toast = "Sleep well  ·  timer finished"
            toastOn = true
        }
    }
    LaunchedEffect(toastOn) {
        if (toastOn) {
            delay(4500)
            toastOn = false
        }
    }
    val showMini by remember { derivedStateOf { listState.firstVisibleItemIndex >= 2 } }
    val activeLine = remember(pos, lyrics) { lyrics.indexOfLast { it.timeMs in 0..pos } }

    MaterialTheme(colorScheme = if (pal.light) lightColorScheme() else darkColorScheme()) {
        Box(
            Modifier.fillMaxSize().drawBehind {
                drawRect(Brush.verticalGradient(listOf(lerp(pal.top, pal.bg, scrollShade.value), pal.bg, pal.bg)))
            }
        ) {
            WallpaperLayer(settings, pal, wallImage, art)
            val glow = if (ui.playing) {
                val transition = rememberInfiniteTransition(label = "ambient")
                val g by transition.animateFloat(
                    initialValue = 0.78f, targetValue = 1.12f,
                    animationSpec = infiniteRepeatable(tween(3200, easing = FastOutSlowInEasing), RepeatMode.Reverse),
                    label = "glow"
                )
                g
            } else 1f
            Box(
                Modifier.offset(150.dp, (-120).dp).size(340.dp).scale(glow)
                    .graphicsLayer { val k = 1f + 0.3f * peak.value; scaleX = k; scaleY = k }
                    .background(Brush.radialGradient(listOf(pal.glow.copy(alpha = 0.38f), Color.Transparent)), CircleShape)
            )
            Box(
                Modifier.align(Alignment.BottomStart).offset((-120).dp, 120.dp).size(320.dp).scale(glow)
                    .background(Brush.radialGradient(listOf(pal.glow2.copy(alpha = 0.32f), Color.Transparent)), CircleShape)
            )

            LazyColumn(
                Modifier.fillMaxSize().statusBarsPadding(),
                state = listState,
                contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 10.dp, bottom = 100.dp + navBottom),
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                item {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text("MOON", color = pal.accent, fontSize = 12.sp, letterSpacing = 4.sp, fontWeight = FontWeight.Bold)
                            Text("Your sound, your space.", color = pal.text, fontSize = 23.sp, fontWeight = FontWeight.Bold)
                        }
                        RoundIcon(Icons.Default.PaletteIcon, pal) {
                            settings.update("palette", (settings.palette + 1) % THEMES.size)
                        }
                        Spacer(Modifier.width(8.dp))
                        RoundIcon(Icons.Default.Settings, pal) { sheet = Sheet.Settings }
                    }
                }

                item {
                    GlassCard(pal, Modifier.fillMaxWidth()) {
                        Column(
                            Modifier.fillMaxWidth(),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    VinylIcon(
                                        pal.accent, pal.text,
                                        Modifier.size(16.dp).graphicsLayer { rotationZ = spin.value }
                                    )
                                    Spacer(Modifier.width(8.dp))
                                    Text("NOW PLAYING", color = pal.muted, fontSize = 11.sp, letterSpacing = 2.sp, fontWeight = FontWeight.Bold)
                                }
                                if (ui.speed != 1f) Text("${ui.speed}x", color = pal.accent, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                            }
                            Box(
                                Modifier.graphicsLayer {
                                    val p = arc.value
                                    val e = MotionConfig.spec.exaggeration.coerceAtMost(1.6f)
                                    translationX = (1f - p) * 110.dp.toPx() * e
                                    translationY = -kotlin.math.sin(Math.PI.toFloat() * (1f - p).coerceIn(0f, 1f)) * 36.dp.toPx() * e
                                    rotationZ = (1f - p) * 14f * e
                                    alpha = p.coerceIn(0f, 1f)
                                }
                            ) {
                                Box(
                                    Modifier.size(190.dp).clip(RoundedCornerShape(32.dp))
                                        .background(Brush.linearGradient(listOf(pal.accent.copy(alpha = .85f), Color(0xFF594D9D), Color(0xFF23263E)))),
                                    contentAlignment = Alignment.Center
                                ) {
                                    val a = art
                                    if (a != null) {
                                        Image(a, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                    } else {
                                        Icon(Icons.Default.GraphicEq, null, tint = Color.White.copy(alpha = .18f), modifier = Modifier.size(150.dp))
                                        Box(Modifier.size(112.dp).clip(CircleShape).background(Color.White.copy(alpha = .12f)), contentAlignment = Alignment.Center) {
                                            Icon(Icons.Default.MusicNote, null, tint = Color.White, modifier = Modifier.size(56.dp))
                                        }
                                    }
                                }
                            }
                            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                                Text(
                                    current?.title ?: "Nothing playing", color = pal.text, fontSize = 21.sp, fontWeight = FontWeight.Bold,
                                    maxLines = 1, softWrap = false, textAlign = TextAlign.Center,
                                    modifier = Modifier.fillMaxWidth().basicMarquee(iterations = Int.MAX_VALUE)
                                )
                                Text(
                                    current?.artist ?: "Add music to begin", color = pal.muted, fontSize = 14.sp,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                                    modifier = Modifier.fillMaxWidth()
                                )
                                if (lyrics.isNotEmpty()) {
                                    val line = lyrics.getOrNull(activeLine)?.takeIf { it.timeMs >= 0 }?.text ?: ""
                                    Box(Modifier.fillMaxWidth().height(24.dp).padding(top = 4.dp), contentAlignment = Alignment.Center) {
                                        Text(line, color = pal.accent, fontSize = 14.sp, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                }
                            }
                            VizView(settings, ui.playing, pal.accent, pal.text, pal.comp1, pal.comp2, Modifier.fillMaxWidth().height(listOf(28, 40, 64, 96)[settings.vizHeight.coerceIn(0, 3)].dp))
                        }
                    }
                }

                item {
                    GlassCard(pal, Modifier.fillMaxWidth()) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Slider(
                                value = drag ?: pos.toFloat().coerceIn(0f, maxOf(dur, 1L).toFloat()),
                                onValueChange = { drag = it },
                                onValueChangeFinished = {
                                    drag?.let {
                                        player.seekTo(it.toLong())
                                        pos = it.toLong()
                                    }
                                    drag = null
                                },
                                valueRange = 0f..maxOf(dur, 1L).toFloat(),
                                colors = SliderDefaults.colors(
                                    thumbColor = pal.accent, activeTrackColor = pal.accent,
                                    inactiveTrackColor = pal.muted.copy(alpha = .3f)
                                )
                            )
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                                Text(clock(drag?.toLong() ?: pos), color = pal.muted, fontSize = 11.sp)
                                Text(clock(dur), color = pal.muted, fontSize = 11.sp)
                            }
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                                MotionButton(onTap = {
                                    val np = (player.currentPosition - 10_000).coerceAtLeast(0)
                                    player.seekTo(np); pos = np
                                }, dir = -1, frequent = true, modifier = Modifier.size(52.dp)) {
                                    Icon(Icons.Default.Replay10, null, tint = pal.muted)
                                }
                                MotionButton(onTap = { if (player.mediaItemCount > 0) player.seekToPrevious() }, dir = -1, frequent = true, modifier = Modifier.size(56.dp)) {
                                    Icon(Icons.Default.SkipPrevious, null, tint = pal.text, modifier = Modifier.size(32.dp))
                                }
                                MotionButton(onTap = { togglePlay() }, frequent = true, modifier = Modifier.size(68.dp).clip(CircleShape).background(pal.accent)) {
                                    Icon(if (ui.playing) Icons.Default.Pause else Icons.Default.PlayArrow, null, tint = pal.onAccent, modifier = Modifier.size(32.dp))
                                }
                                MotionButton(onTap = { if (player.mediaItemCount > 0) player.seekToNext() }, dir = 1, frequent = true, modifier = Modifier.size(56.dp)) {
                                    Icon(Icons.Default.SkipNext, null, tint = pal.text, modifier = Modifier.size(32.dp))
                                }
                                MotionButton(onTap = {
                                    val np = player.currentPosition + 10_000
                                    player.seekTo(np); pos = np
                                }, dir = 1, frequent = true, modifier = Modifier.size(52.dp)) {
                                    Icon(Icons.Default.Forward10, null, tint = pal.muted)
                                }
                            }
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                                IconButton(onClick = {
                                    player.shuffleModeEnabled = !player.shuffleModeEnabled
                                    settings.savePlayback(player.shuffleModeEnabled, player.repeatMode, ui.speed)
                                }) { Icon(Icons.Default.Shuffle, null, tint = if (ui.shuffle) pal.accent else pal.muted) }
                                IconButton(onClick = {
                                    player.repeatMode = when (player.repeatMode) {
                                        Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
                                        Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
                                        else -> Player.REPEAT_MODE_OFF
                                    }
                                    settings.savePlayback(player.shuffleModeEnabled, player.repeatMode, ui.speed)
                                }) {
                                    Icon(
                                        if (ui.repeat == Player.REPEAT_MODE_ONE) Icons.Default.RepeatOne else Icons.Default.Repeat,
                                        null, tint = if (ui.repeat == Player.REPEAT_MODE_OFF) pal.muted else pal.accent
                                    )
                                }
                                Box(
                                    Modifier.size(48.dp).clip(CircleShape).clickable {
                                        val steps = listOf(0.75f, 1f, 1.25f, 1.5f, 2f)
                                        val next = steps[(steps.indexOfFirst { it == ui.speed } + 1).mod(steps.size)]
                                        player.setPlaybackSpeed(next)
                                        settings.savePlayback(player.shuffleModeEnabled, player.repeatMode, next)
                                    },
                                    contentAlignment = Alignment.Center
                                ) {
                                    Text("${ui.speed}x", color = if (ui.speed != 1f) pal.accent else pal.muted, fontSize = 13.sp, fontWeight = FontWeight.Bold)
                                }
                                SleepButton(pal) { sheet = Sheet.Sleep }
                                IconButton(onClick = { sheet = Sheet.Lyrics }) {
                                    Icon(Icons.Default.Subject, null, tint = if (lyrics.isNotEmpty()) pal.accent else pal.muted)
                                }
                                IconButton(onClick = { sheet = Sheet.Sound }) {
                                    Icon(Icons.Default.Equalizer, null, tint = pal.muted)
                                }
                            }
                        }
                    }
                }

                item {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("YOUR LIBRARY", color = pal.text, fontSize = 13.sp, letterSpacing = 2.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                        TextButton(onClick = { addMusic() }) {
                            Icon(Icons.Default.Add, null, tint = pal.accent)
                            Text(" Add music", color = pal.accent)
                        }
                    }
                }
                item {
                    OutlinedTextField(
                        value = query, onValueChange = { query = it },
                        modifier = Modifier.fillMaxWidth(), singleLine = true,
                        placeholder = { Text("Search songs or artists…", color = pal.muted) },
                        leadingIcon = { Icon(Icons.Default.Search, null, tint = pal.muted) },
                        shape = RoundedCornerShape(18.dp),
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = pal.accent, unfocusedBorderColor = pal.muted.copy(alpha = .3f),
                            focusedTextColor = pal.text, unfocusedTextColor = pal.text, cursorColor = pal.accent
                        )
                    )
                }
                item {
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        item { Chip("All", view == "all", pal) { view = "all" } }
                        item { Chip("Favorites", view == "fav", pal) { view = "fav" } }
                        items(playlists, key = { it.id }) { pl ->
                            Chip(pl.name, view == "pl:" + pl.id, pal) { view = "pl:" + pl.id }
                        }
                        item { Chip("+ Playlist", false, pal) { nameText = ""; nameDialog = "new" } }
                    }
                }
                if (folderList.isNotEmpty()) {
                    item {
                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("FOLDERS  ·  each folder plays on its own", color = pal.muted, fontSize = 11.sp, letterSpacing = 1.sp, fontWeight = FontWeight.Bold)
                            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                items(folderList, key = { it.first }) { f ->
                                    Chip(f.second + " (" + f.third + ")", view == "dir:" + f.first, pal) { view = "dir:" + f.first }
                                }
                            }
                        }
                    }
                }
                item {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Box {
                            Chip("Sort: " + sortLabel(settings.sort, settings.sortDesc == 1) + "  ▾", false, pal) { sortMenu = true }
                            DropdownMenu(expanded = sortMenu, onDismissRequest = { sortMenu = false }) {
                                SORT_NAMES.forEachIndexed { i, n ->
                                    DropdownMenuItem(
                                        text = {
                                            Text(if (settings.sort == i) n + (if (settings.sortDesc == 1) "   ↓ reversed" else "   ↑") else n)
                                        },
                                        onClick = {
                                            if (settings.sort == i) {
                                                settings.update("sortdesc", 1 - settings.sortDesc)
                                            } else {
                                                settings.update("sort", i)
                                                settings.update("sortdesc", 0)
                                            }
                                            sortMenu = false
                                        }
                                    )
                                }
                            }
                        }
                        Chip("Scan device", false, pal) { requestScan() }
                        if (view.startsWith("dir:") || currentPlaylist != null) {
                            Chip("Play all", false, pal) { startQueue(visible, 0) }
                            Chip("Shuffle", false, pal) {
                                player.shuffleModeEnabled = true
                                settings.savePlayback(true, player.repeatMode, ui.speed)
                                startQueue(visible, 0)
                            }
                        }
                        if (currentPlaylist != null) {
                            Chip("Rename", false, pal) { nameText = currentPlaylist.name; nameDialog = "rename" }
                            Chip("Delete", false, pal) {
                                persistPl(playlists.filter { it.id != currentPlaylist.id })
                                view = "all"
                            }
                        }
                    }
                }

                if (visible.isEmpty()) {
                    item {
                        Column(Modifier.fillMaxWidth().padding(24.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(
                                if (songs.isEmpty()) "No songs yet. Moon finds the music on your phone automatically once you allow access."
                                else "No matching songs.",
                                color = pal.muted
                            )
                            if (songs.isEmpty()) PulseCta { Chip("Scan device", true, pal) { requestScan() } }
                        }
                    }
                }

                itemsIndexed(visible, key = { _, s -> s.uri }) { index, song ->
                    val isCur = song.uri == ui.mediaId
                    Row(
                        Modifier.fillMaxWidth().staggerIn(index, song.uri, seenRows, MotionConfig.spec.stagger).clip(RoundedCornerShape(Dimens.ROW))
                            .background(if (isCur) pal.accent.copy(alpha = .18f) else pal.panel)
                            .border(0.5.dp, Color.White.copy(alpha = if (pal.light) 0.6f else 0.1f), RoundedCornerShape(Dimens.ROW))
                            .clickable { play(index) }
                            .padding(start = 12.dp, top = 8.dp, bottom = 8.dp, end = 2.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Box(Modifier.size(42.dp).clip(RoundedCornerShape(12.dp)).background(pal.accent.copy(alpha = .18f)), contentAlignment = Alignment.Center) {
                            if (isCur) {
                                VinylIcon(
                                    pal.accent, pal.text,
                                    Modifier.size(30.dp).graphicsLayer { rotationZ = spin.value }
                                )
                            } else {
                                Icon(Icons.Default.MusicNote, null, tint = pal.accent)
                            }
                        }
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(song.title, color = pal.text, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            val folder = song.path.substringBeforeLast('/', "").substringAfterLast('/')
                            val extra = (if (folder.isNotEmpty()) " · " + folder else "") +
                                (if (song.durationMs > 0) " · " + clock(song.durationMs) else "")
                            Text(song.artist + extra, color = pal.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        FavHeart(song.fav, pal) { persist(songs.map { if (it.uri == song.uri) it.copy(fav = !it.fav) else it }) }
                        Box {
                            IconButton(onClick = { menuFor = song.uri }) { Icon(Icons.Default.MoreVert, null, tint = pal.muted) }
                            DropdownMenu(expanded = menuFor == song.uri, onDismissRequest = { menuFor = null }) {
                                DropdownMenuItem(text = { Text("Add to playlist") }, onClick = { menuFor = null; addTo = song.uri })
                                if (currentPlaylist != null) {
                                    DropdownMenuItem(text = { Text("Remove from this playlist") }, onClick = {
                                        menuFor = null
                                        persistPl(playlists.map { if (it.id == currentPlaylist.id) it.copy(uris = it.uris - song.uri) else it })
                                    })
                                }
                                DropdownMenuItem(text = { Text("Remove from library") }, onClick = { menuFor = null; remove(song) })
                            }
                        }
                    }
                }
            }

            Box(
                Modifier.align(Alignment.TopCenter).fillMaxWidth().height(80.dp)
                    .graphicsLayer { alpha = scrollShade.value }
                    .background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = if (pal.light) 0.16f else 0.5f), Color.Transparent)))
            )

            AnimatedVisibility(
                visible = customizing,
                enter = fadeIn(tween(Motion.MEDIUM, easing = Motion.EaseOut)) +
                    scaleIn(tween(Motion.MEDIUM, easing = Motion.EaseOut), initialScale = 0.82f, transformOrigin = TransformOrigin(0.93f, 0.03f)),
                exit = fadeOut(tween(Motion.SHORT, easing = Motion.EaseIn)) +
                    scaleOut(tween(Motion.SHORT, easing = Motion.EaseIn), targetScale = 0.9f, transformOrigin = TransformOrigin(0.93f, 0.03f))
            ) {
                BackHandler { customizing = false }
                CustomizeWindow(
                    d = draft, pal = pal, songColor = songColor, art = art, photo = draftPhoto,
                    onPickPhoto = { wallPicker.launch(arrayOf("image/*")) },
                    onRecrop = { recrop() },
                    onApply = { applyCustomize() },
                    onCancel = { customizing = false }
                )
            }

            cropSource?.let { bmp ->
                BackHandler { cropSource = null }
                val dm = ctx.resources.displayMetrics
                CropScreen(
                    bmp = bmp,
                    screenAspect = dm.heightPixels.toFloat() / dm.widthPixels.toFloat(),
                    onCancel = { cropSource = null },
                    onDone = { x, y, w, h -> finishCrop(x, y, w, h) }
                )
            }

            AnimatedVisibility(
                visible = scanning,
                modifier = Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(horizontal = 18.dp, vertical = 2.dp)
            ) {
                LinearProgressIndicator(
                    color = pal.accent, trackColor = pal.accent.copy(alpha = 0.2f),
                    modifier = Modifier.fillMaxWidth().height(3.dp).clip(CircleShape)
                )
            }

            AnimatedVisibility(
                visible = showMini && current != null && sheet == Sheet.None && !customizing,
                modifier = Modifier.align(Alignment.BottomCenter).padding(horizontal = 14.dp).padding(bottom = navBottom + 10.dp),
                enter = slideInVertically(spring(dampingRatio = 0.62f, stiffness = Spring.StiffnessMediumLow)) { it } + fadeIn(tween(Motion.SHORT)),
                exit = slideOutVertically(tween(Motion.SHORT, easing = Motion.EaseIn)) { it } + fadeOut(tween(Motion.SHORT))
            ) {
                MiniPlayer(
                    title = current?.title ?: "", artist = current?.artist ?: "", playing = ui.playing, pal = pal, spin = spin,
                    onToggle = { togglePlay() },
                    onPrev = { if (player.mediaItemCount > 0) player.seekToPrevious() },
                    onNext = { if (player.mediaItemCount > 0) player.seekToNext() },
                    onOpen = { scope.launch { listState.animateScrollToItem(0) } }
                )
            }

            AnimatedVisibility(
                visible = toastOn,
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = navBottom + 90.dp).padding(horizontal = 24.dp),
                enter = scaleIn(spring(dampingRatio = 0.55f, stiffness = Spring.StiffnessMediumLow), initialScale = 0.6f) + fadeIn(tween(Motion.SHORT)),
                exit = fadeOut(tween(Motion.SHORT, easing = Motion.EaseIn)) + slideOutVertically(tween(Motion.SHORT)) { it / 2 }
            ) {
                EndToast(toast, pal)
            }

            val nd = nameDialog
            if (nd != null) {
                AlertDialog(
                    onDismissRequest = { nameDialog = null },
                    containerColor = pal.bg, titleContentColor = pal.text, textContentColor = pal.text,
                    title = { Text(if (nd == "rename") "Rename playlist" else "New playlist") },
                    text = {
                        OutlinedTextField(
                            value = nameText, onValueChange = { nameText = it }, singleLine = true,
                            placeholder = { Text("Playlist name", color = pal.muted) },
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedBorderColor = pal.accent, unfocusedBorderColor = pal.muted.copy(alpha = .3f),
                                focusedTextColor = pal.text, unfocusedTextColor = pal.text, cursorColor = pal.accent
                            )
                        )
                    },
                    confirmButton = {
                        TextButton(onClick = {
                            val name = nameText.trim()
                            if (name.isNotEmpty()) {
                                if (nd == "rename") {
                                    val cp = currentPlaylist
                                    if (cp != null) persistPl(playlists.map { if (it.id == cp.id) it.copy(name = name) else it })
                                } else {
                                    val first = if (nd.startsWith("newfor:")) listOf(nd.removePrefix("newfor:")) else emptyList()
                                    val pl = Playlist(java.util.UUID.randomUUID().toString(), name, first)
                                    persistPl(playlists + pl)
                                    view = "pl:" + pl.id
                                }
                            }
                            nameDialog = null
                        }) { Text("Save", color = pal.accent) }
                    },
                    dismissButton = { TextButton(onClick = { nameDialog = null }) { Text("Cancel", color = pal.muted) } }
                )
            }

            val at = addTo
            if (at != null) {
                AlertDialog(
                    onDismissRequest = { addTo = null },
                    containerColor = pal.bg, titleContentColor = pal.text, textContentColor = pal.text,
                    title = { Text("Add to playlist") },
                    text = {
                        Column(Modifier.verticalScroll(rememberScrollState())) {
                            playlists.forEach { pl ->
                                TextButton(onClick = {
                                    persistPl(playlists.map { if (it.id == pl.id && at !in it.uris) it.copy(uris = it.uris + at) else it })
                                    addTo = null
                                }) { Text(pl.name, color = pal.text) }
                            }
                            TextButton(onClick = { addTo = null; nameText = ""; nameDialog = "newfor:" + at }) {
                                Text("+ New playlist", color = pal.accent)
                            }
                        }
                    },
                    confirmButton = {},
                    dismissButton = { TextButton(onClick = { addTo = null }) { Text("Close", color = pal.muted) } }
                )
            }

            if (sheet != Sheet.None) {
                ModalBottomSheet(
                    onDismissRequest = { sheet = Sheet.None },
                    sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
                    containerColor = pal.bg,
                    contentColor = pal.text
                ) {
                    when (sheet) {
                        Sheet.Settings -> SettingsSheet(
                            settings, pal, folders, scanStatus,
                            onAddFolder = { folderPicker.launch(null) },
                            onRescan = { scanFolders(folders.map { Uri.parse(it) }) },
                            onRemoveFolder = { f ->
                                val l = folders - f
                                folders = l
                                Library.saveFoldersAsync(ctx, l)
                            },
                            onReactive = { setReactive(it) },
                            onScanDevice = { requestScan() },
                            onRestoreHidden = { Library.saveHiddenAsync(ctx, emptySet()); requestScan() },
                            onCustomize = { sheet = Sheet.None; customizing = true }
                        )
                        Sheet.Sound -> SoundSheet(settings, pal, ui, player)
                        Sheet.Sleep -> SleepSheet(pal)
                        Sheet.Lyrics -> LyricsSheet(
                            hasSong = current != null, lyrics = lyrics, active = activeLine, pal = pal,
                            onLoad = { lrcPicker.launch(arrayOf("*/*")) },
                            onRemove = {
                                current?.let { Library.deleteLyrics(ctx, it.uri) }
                                lyrics = emptyList()
                            }
                        )
                        Sheet.None -> {}
                    }
                }
            }
        }
    }
}
