package com.moon.player

import android.graphics.Bitmap
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import kotlin.math.hypot
import kotlin.math.pow
import kotlin.math.sqrt

/** JNI bridge to native Rust library `libmoon_core.so` with safe JVM fallback for previews. */
object MoonCore {
    private val nativeLoaded: Boolean = try {
        System.loadLibrary("moon_core")
        true
    } catch (_: UnsatisfiedLinkError) {
        false
    }

    @JvmStatic
    private external fun nativeSortAndFilter(
        songsJson: String,
        playsJson: String,
        query: String,
        mode: Int,
        desc: Boolean,
        folderView: Boolean,
    ): String

    @JvmStatic
    private external fun nativeParseLrc(raw: String): String

    @JvmStatic
    private external fun nativeLyricKey(uri: String): String

    @JvmStatic
    private external fun nativeDominantColor(pixels: IntArray): Int

    @JvmStatic
    private external fun nativeProcessFft(fft: ByteArray, smooth: FloatArray): FloatArray

    @JvmStatic
    private external fun nativeInterpolateEq(presetIdx: Int, numBands: Int, minMb: Int, maxMb: Int): IntArray

    @JvmStatic
    private external fun nativeComputeVolume(
        posMs: Long,
        durMs: Long,
        fadeMs: Long,
        sleepLeftMs: Long,
        isPlaying: Boolean,
    ): Float

    fun sortAndFilter(
        list: List<Song>,
        plays: Map<String, Int>,
        query: String,
        mode: Int,
        desc: Boolean,
        folderView: Boolean,
    ): List<Song> {
        if (list.isEmpty()) return emptyList()
        if (nativeLoaded) {
            val songsArr = JSONArray()
            for (s in list) {
                songsArr.put(
                    JSONObject()
                        .put("uri", s.uri)
                        .put("title", s.title)
                        .put("artist", s.artist)
                        .put("album", s.album)
                        .put("durationMs", s.durationMs)
                        .put("fav", s.fav)
                        .put("path", s.path)
                )
            }
            val playsObj = JSONObject()
            for ((k, v) in plays) playsObj.put(k, v)
            val urisJson = nativeSortAndFilter(
                songsArr.toString(),
                playsObj.toString(),
                query,
                mode,
                desc,
                folderView
            )
            val byUri = list.associateBy { it.uri }
            val arr = JSONArray(urisJson)
            val out = ArrayList<Song>(arr.length())
            for (i in 0 until arr.length()) {
                byUri[arr.getString(i)]?.let { out.add(it) }
            }
            return out
        }
        return fallbackFilterAndSort(list, plays, query, mode, desc, folderView)
    }

    fun parseLrc(raw: String): List<LyricLine> {
        if (nativeLoaded) {
            val arr = JSONArray(nativeParseLrc(raw))
            return List(arr.length()) { i ->
                val o = arr.getJSONObject(i)
                LyricLine(o.getLong("timeMs"), o.getString("text"))
            }
        }
        return fallbackParseLrc(raw)
    }

    fun lyricKey(uri: String): String {
        if (nativeLoaded) return nativeLyricKey(uri)
        val digest = MessageDigest.getInstance("SHA-256").digest(uri.toByteArray())
        return digest.take(16).joinToString("") { "%02x".format(it) }
    }

    fun dominantColor(bmp: Bitmap): Int {
        val small = Bitmap.createScaledBitmap(bmp, 24, 24, true)
        val pixels = IntArray(24 * 24)
        small.getPixels(pixels, 0, 24, 0, 0, 24, 24)
        if (nativeLoaded) return nativeDominantColor(pixels)
        var r = 0.0
        var g = 0.0
        var b = 0.0
        var total = 0.0
        val hsv = FloatArray(3)
        for (px in pixels) {
            android.graphics.Color.colorToHSV(px, hsv)
            val w = 0.05 + hsv[1] * hsv[2]
            r += android.graphics.Color.red(px) * w
            g += android.graphics.Color.green(px) * w
            b += android.graphics.Color.blue(px) * w
            total += w
        }
        if (total <= 0.0) return android.graphics.Color.GRAY
        return android.graphics.Color.rgb((r / total).toInt(), (g / total).toInt(), (b / total).toInt())
    }

    fun processFft(fft: ByteArray, smooth: FloatArray): FloatArray {
        if (nativeLoaded) return nativeProcessFft(fft, smooth)
        val n = 32
        val bins = fft.size / 2
        val usable = (bins * 0.6f).toInt().coerceAtLeast(n + 2)
        val out = FloatArray(n)
        for (i in 0 until n) {
            val lo = 1 + ((usable - 1) * (i.toFloat() / n).pow(2)).toInt()
            val hi = maxOf(lo + 1, 1 + ((usable - 1) * ((i + 1).toFloat() / n).pow(2)).toInt())
            var sum = 0f
            var cnt = 0
            for (k in lo until minOf(hi, bins)) {
                sum += hypot(fft[2 * k].toInt().toFloat(), fft[2 * k + 1].toInt().toFloat())
                cnt++
            }
            val mag = if (cnt > 0) sum / cnt else 0f
            val lvl = sqrt((mag / 70f).coerceIn(0f, 1f))
            smooth[i] = maxOf(lvl, smooth[i] * 0.82f)
            out[i] = smooth[i]
        }
        return out
    }

    fun interpolateEq(presetIdx: Int, numBands: Int, minMb: Int, maxMb: Int): IntArray {
        if (nativeLoaded) return nativeInterpolateEq(presetIdx, numBands, minMb, maxMb)
        val curve = EQ_PRESETS[presetIdx.coerceIn(0, EQ_PRESETS.lastIndex)].gains
        return IntArray(numBands) { b ->
            val t = if (numBands <= 1) 0f else b.toFloat() / (numBands - 1) * (curve.size - 1)
            val lo = t.toInt().coerceAtMost(curve.size - 2)
            val db = curve[lo] + (curve[lo + 1] - curve[lo]) * (t - lo)
            (db * 100).toInt().coerceIn(minMb, maxMb)
        }
    }

    fun computeVolume(
        posMs: Long,
        durMs: Long,
        fadeMs: Long,
        sleepLeftMs: Long,
        isPlaying: Boolean,
    ): Float {
        if (nativeLoaded) return nativeComputeVolume(posMs, durMs, fadeMs, sleepLeftMs, isPlaying)
        var v = 1f
        if (fadeMs > 0 && isPlaying) {
            if (posMs < fadeMs) v = minOf(v, (posMs.toFloat() / fadeMs).coerceIn(0f, 1f))
            if (durMs > 0 && durMs - posMs < fadeMs) v = minOf(v, ((durMs - posMs).toFloat() / fadeMs).coerceIn(0f, 1f))
        }
        if (sleepLeftMs in 1..7_999) {
            v = minOf(v, sleepLeftMs / 8000f)
        }
        return v
    }

    private fun fallbackFilterAndSort(
        list: List<Song>,
        plays: Map<String, Int>,
        query: String,
        mode: Int,
        desc: Boolean,
        folderView: Boolean,
    ): List<Song> {
        val terms = query.trim().lowercase().split(' ').filter { it.isNotEmpty() }
        val found = if (terms.isEmpty()) list else list.filter { sg ->
            val hay = (sg.title + " " + sg.artist + " " + sg.album + " " + sg.path).lowercase()
            terms.all { hay.contains(it) }
        }
        val sorted = when (mode) {
            1 -> found.sortedBy { it.title.lowercase() }
            2 -> found.sortedBy { it.artist.lowercase() }
            3 -> found.sortedBy { it.durationMs }
            4 -> found.sortedBy { it.album.lowercase() }
            5 -> found.sortedBy { it.path.lowercase() }
            6 -> found.sortedByDescending { plays[it.uri] ?: 0 }
            7 -> found.sortedByDescending { if (it.fav) 1 else 0 }
            else -> if (folderView) found.sortedBy { it.path.substringAfterLast('/').lowercase() } else found
        }
        return if (desc) sorted.reversed() else sorted
    }

    private fun fallbackParseLrc(raw: String): List<LyricLine> {
        val ts = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
        val out = mutableListOf<LyricLine>()
        for (line in raw.lines()) {
            val stamps = ts.findAll(line).toList()
            if (stamps.isEmpty()) {
                val t = line.trim()
                if (t.isNotEmpty() && !t.startsWith("[")) out.add(LyricLine(-1L, t))
                continue
            }
            val text = line.replace(ts, "").trim()
            for (m in stamps) {
                val mm = m.groupValues[1].toLong()
                val ss = m.groupValues[2].toLong()
                val fr = m.groupValues[3]
                val frac = when (fr.length) {
                    0 -> 0L
                    1 -> fr.toLong() * 100
                    2 -> fr.toLong() * 10
                    else -> fr.take(3).toLong()
                }
                out.add(LyricLine((mm * 60 + ss) * 1000 + frac, text))
            }
        }
        return if (out.any { it.timeMs >= 0 }) out.filter { it.timeMs >= 0 }.sortedBy { it.timeMs } else out
    }
}
