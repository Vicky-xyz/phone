package com.moon.player

import android.content.Context
import android.media.audiofx.BassBoost
import android.media.audiofx.Equalizer
import android.media.audiofx.Visualizer
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlin.math.abs

/** Shared ExoPlayer + Rust-backed DSP/fade/FFT with idle-suspending loops and clean release. */
object PlayerHolder {
    private var player: ExoPlayer? = null
    private var eq: Equalizer? = null
    private var boost: BassBoost? = null
    private var eqPreset = 0
    private var countedId: String? = null
    private var boostStrength = 0
    private var scope: CoroutineScope = newScope()
    private var volumeJob: Job? = null
    private var vizJob: Job? = null
    private var appCtx: Context? = null

    var vizLevels by mutableStateOf(FloatArray(32))
    @Volatile var vizVisible = true
        set(value) {
            field = value
            syncVizLoop()
        }
    private var viz: Visualizer? = null
    private var vizWanted = false
    private var fft = ByteArray(0)
    private val smooth = FloatArray(32)

    fun peek(): ExoPlayer? = player

    var fadeMs by mutableLongStateOf(0L)
    var sleepEndAt by mutableLongStateOf(0L)
    var sleepAtTrackEnd by mutableStateOf(false)
    var sleepEnded by mutableIntStateOf(0)

    private fun newScope() = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    fun get(ctx: Context): ExoPlayer {
        player?.let { return it }
        appCtx = ctx.applicationContext
        if (!scope.isActive) scope = newScope()
        val p = ExoPlayer.Builder(ctx.applicationContext)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(C.USAGE_MEDIA)
                    .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                    .build(),
                true
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_LOCAL)
            .build()
        p.addListener(object : Player.Listener {
            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                rebuildEffects()
                rebuildVisualizer()
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                refreshWidget()
                syncVolumeLoop()
                syncVizLoop()
            }

            override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
                refreshWidget()
            }

            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                refreshWidget()
                appCtx?.let { Library.saveLastIndex(it, p.currentMediaItemIndex, mediaItem) }
                val auto = reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO ||
                    reason == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT
                if (sleepAtTrackEnd && auto) {
                    p.pause()
                    sleepAtTrackEnd = false
                    sleepEnded += 1
                }
            }
        })
        player = p
        rebuildEffects()
        syncVolumeLoop()
        syncVizLoop()
        return p
    }

    fun release() {
        volumeJob?.cancel()
        volumeJob = null
        vizJob?.cancel()
        vizJob = null
        scope.cancel()
        try { viz?.release() } catch (_: Throwable) {}
        try { eq?.release() } catch (_: Throwable) {}
        try { boost?.release() } catch (_: Throwable) {}
        try { player?.release() } catch (_: Throwable) {}
        viz = null
        eq = null
        boost = null
        player = null
        countedId = null
    }

    fun startSleep(minutes: Int) {
        sleepAtTrackEnd = false
        sleepEndAt = SystemClock.elapsedRealtime() + minutes * 60_000L
        syncVolumeLoop()
    }

    fun sleepAtEndOfTrack() {
        sleepEndAt = 0L
        sleepAtTrackEnd = true
        syncVolumeLoop()
    }

    fun cancelSleep() {
        sleepEndAt = 0L
        sleepAtTrackEnd = false
        syncVolumeLoop()
    }

    fun setEffects(preset: Int, bass: Int) {
        eqPreset = preset
        boostStrength = bass
        rebuildEffects()
    }

    private fun refreshWidget() {
        try {
            appCtx?.let { MoonWidget.update(it) }
        } catch (_: Throwable) {
        }
    }

    fun setVisualizer(on: Boolean) {
        vizWanted = on
        rebuildVisualizer()
    }

    private fun rebuildVisualizer() {
        try { viz?.release() } catch (_: Throwable) {}
        viz = null
        if (!vizWanted) {
            syncVizLoop()
            return
        }
        val p = player ?: return
        val id = p.audioSessionId
        if (id == C.AUDIO_SESSION_ID_UNSET) return
        try {
            val v = Visualizer(id)
            val range = Visualizer.getCaptureSizeRange()
            v.setCaptureSize(1024.coerceIn(range[0], range[1]))
            v.setEnabled(true)
            fft = ByteArray(v.captureSize)
            viz = v
        } catch (_: Throwable) {
        }
        syncVizLoop()
    }

    private fun syncVizLoop() {
        val p = player
        val shouldRun = p != null && viz != null && vizVisible && p.isPlaying
        if (!shouldRun) {
            vizJob?.cancel()
            vizJob = null
            return
        }
        if (vizJob?.isActive == true) return
        vizJob = scope.launch {
            while (isActive) {
                delay(40)
                val v = viz ?: break
                val pl = player ?: break
                if (!vizVisible || !pl.isPlaying) break
                if (v.getFft(fft) != Visualizer.SUCCESS) continue
                vizLevels = MoonCore.processFft(fft, smooth)
            }
        }
    }

    private fun syncVolumeLoop() {
        val p = player
        val shouldRun = p != null && (p.isPlaying || sleepEndAt > 0L)
        if (!shouldRun) {
            volumeJob?.cancel()
            volumeJob = null
            if (p != null && abs(p.volume - 1f) > 0.01f) p.volume = 1f
            return
        }
        if (volumeJob?.isActive == true) return
        volumeJob = scope.launch {
            while (isActive) {
                delay(120)
                val pl = player ?: break
                val cur = pl.currentMediaItem?.mediaId
                if (pl.currentPosition < 3_000L) {
                    countedId = null
                } else if (cur != null && cur != countedId && pl.isPlaying && pl.currentPosition > 15_000L) {
                    countedId = cur
                    appCtx?.let { Library.incPlayAsync(it, cur) }
                }
                val sleepLeft = if (sleepEndAt > 0L) sleepEndAt - SystemClock.elapsedRealtime() else -1L
                var targetVol = MoonCore.computeVolume(
                    posMs = pl.currentPosition,
                    durMs = pl.duration,
                    fadeMs = fadeMs,
                    sleepLeftMs = sleepLeft,
                    isPlaying = pl.isPlaying
                )
                if (sleepEndAt > 0L && sleepLeft <= 0L) {
                    pl.pause()
                    sleepEndAt = 0L
                    sleepEnded += 1
                    targetVol = 1f
                }
                if (abs(pl.volume - targetVol) > 0.01f) pl.volume = targetVol
                if (!pl.isPlaying && sleepEndAt == 0L) break
            }
        }
    }

    private fun rebuildEffects() {
        val p = player ?: return
        val id = p.audioSessionId
        if (id == C.AUDIO_SESSION_ID_UNSET) return
        try { eq?.release() } catch (_: Throwable) {}
        try { boost?.release() } catch (_: Throwable) {}
        eq = null
        boost = null
        try {
            val e = Equalizer(0, id)
            val n = e.numberOfBands.toInt()
            val range = e.bandLevelRange
            val bands = MoonCore.interpolateEq(eqPreset, n, range[0].toInt(), range[1].toInt())
            for (b in bands.indices) {
                e.setBandLevel(b.toShort(), bands[b].toShort())
            }
            e.setEnabled(true)
            eq = e
        } catch (_: Throwable) {
        }
        try {
            val bb = BassBoost(0, id)
            if (bb.strengthSupported) {
                bb.setStrength(boostStrength.coerceIn(0, 1000).toShort())
                bb.setEnabled(boostStrength > 0)
            }
            boost = bb
        } catch (_: Throwable) {
        }
    }
}
