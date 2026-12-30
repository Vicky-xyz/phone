package com.moon.player

import android.net.Uri
import android.os.SystemClock
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.exoplayer.ExoPlayer
import kotlinx.coroutines.delay

private fun folderLabel(f: String): String = Uri.parse(f).lastPathSegment ?: f

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsSheet(
    s: AppSettings,
    pal: Palette,
    folders: List<String>,
    scanStatus: String,
    onAddFolder: () -> Unit,
    onRescan: () -> Unit,
    onRemoveFolder: (String) -> Unit,
    onReactive: (Boolean) -> Unit,
    onScanDevice: () -> Unit,
    onRestoreHidden: () -> Unit,
    onCustomize: () -> Unit,
) {
    SheetBody {
        Text("Settings", color = pal.text, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        Chip("Customize appearance…", false, pal, onCustomize)
        Text("Themes, wallpaper, glass, shadows and the visualizer have their own window, so a stray touch can't change them.", color = pal.muted, fontSize = 12.sp)
        CollapsibleSection("AUDIO-REACTIVE VISUALIZER", pal) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Chip("On", s.reactive == 1, pal) { onReactive(true) }
                Chip("Off", s.reactive == 0, pal) { onReactive(false) }
            }
            Text(
                "Makes the visualizer move with the music. Android asks for the microphone permission for this, but Moon only reads its own playback and never records or stores audio.",
                color = pal.muted, fontSize = 12.sp
            )
        }
        CollapsibleSection("SORTING", pal) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SORT_NAMES.forEachIndexed { i, n -> Chip(n, s.sort == i, pal) { s.update("sort", i); s.update("sortdesc", 0) } }
            }
            ChipGroup("SORT DIRECTION", listOf("Normal", "Reverse"), s.sortDesc, pal) { s.update("sortdesc", it) }
        }
        CollapsibleSection("DEVICE MUSIC", pal) {
            Text("Moon finds the music on your phone automatically every time it opens and plays each file straight from its location.", color = pal.muted, fontSize = 13.sp)
            ChipGroup("PLAY EACH FOLDER SEPARATELY", listOf("Off", "On"), s.folderSep, pal) { s.update("foldersep", it) }
            Text("On: tapping a song plays only the songs from the same folder, and next / previous stay inside it.", color = pal.muted, fontSize = 12.sp)
            Label("IGNORE SONGS SHORTER THAN", pal)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(0, 30, 60).forEach { sec ->
                    Chip(if (sec == 0) "Nothing" else "${sec}s", s.minLenSec == sec, pal) { s.update("minlen", sec) }
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Chip("Scan device now", false, pal, onScanDevice)
                Chip("Restore removed songs", false, pal, onRestoreHidden)
            }
        }
        CollapsibleSection("MUSIC FOLDERS", pal) {
            if (folders.isEmpty()) Text("No folders added yet.", color = pal.muted, fontSize = 13.sp)
            folders.forEach { f ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(folderLabel(f), color = pal.text, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    TextButton(onClick = { onRemoveFolder(f) }) { Text("Remove", color = pal.muted) }
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Chip("+ Add folder", false, pal, onAddFolder)
                Chip("Rescan", false, pal, onRescan)
            }
            if (scanStatus.isNotEmpty()) Text(scanStatus, color = pal.accent, fontSize = 12.sp)
            Text("Songs found are added to your library. Removing a folder here doesn't delete its songs from the library.", color = pal.muted, fontSize = 12.sp)
        }
        CollapsibleSection("HOME-SCREEN WIDGET", pal) {
            Text("Long-press an empty spot on your home screen, open Widgets and add Moon.", color = pal.muted, fontSize = 13.sp)
        }
        Text("Moon 2.9 (Rust core)", color = pal.muted, fontSize = 12.sp, modifier = Modifier.padding(top = 8.dp))
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SoundSheet(s: AppSettings, pal: Palette, ui: PlayerUi, player: ExoPlayer) {
    var bass by remember { mutableFloatStateOf(s.bass.toFloat()) }
    var fade by remember { mutableFloatStateOf(s.fadeSec.toFloat()) }
    val sliderColors = SliderDefaults.colors(
        thumbColor = pal.accent, activeTrackColor = pal.accent, inactiveTrackColor = pal.muted.copy(alpha = .3f)
    )
    SheetBody {
        Text("Sound", color = pal.text, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        Label("EQUALIZER PRESET", pal)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            EQ_PRESETS.forEachIndexed { i, p ->
                Chip(p.name, s.eqPreset == i, pal) {
                    s.update("eq", i)
                    PlayerHolder.setEffects(i, s.bass)
                }
            }
        }
        Label("BASS BOOST  ${(bass / 10).toInt()}%", pal)
        Slider(
            value = bass, onValueChange = { bass = it },
            onValueChangeFinished = {
                s.update("bass", bass.toInt())
                PlayerHolder.setEffects(s.eqPreset, bass.toInt())
            },
            valueRange = 0f..1000f, colors = sliderColors
        )
        Label("FADE BETWEEN SONGS  ${if (fade.toInt() == 0) "Off" else "${fade.toInt()}s"}", pal)
        Slider(
            value = fade, onValueChange = { fade = it },
            onValueChangeFinished = {
                s.update("fade", fade.toInt())
                PlayerHolder.fadeMs = fade.toInt() * 1000L
            },
            valueRange = 0f..10f, steps = 9, colors = sliderColors
        )
        Label("PLAYBACK SPEED", pal)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(0.75f, 1f, 1.25f, 1.5f, 2f).forEach { sp ->
                Chip("${sp}x", ui.speed == sp, pal) {
                    player.setPlaybackSpeed(sp)
                    s.savePlayback(player.shuffleModeEnabled, player.repeatMode, sp)
                }
            }
        }
        Text("Equalizer and bass boost depend on your phone's audio hardware.", color = pal.muted, fontSize = 12.sp)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SleepSheet(pal: Palette) {
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(Unit) {
        while (true) {
            now = SystemClock.elapsedRealtime()
            delay(1000)
        }
    }
    SheetBody {
        Text("Sleep timer", color = pal.text, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        val status = when {
            PlayerHolder.sleepEndAt > 0 -> "Music stops in " + clock((PlayerHolder.sleepEndAt - now).coerceAtLeast(0))
            PlayerHolder.sleepAtTrackEnd -> "Music stops when this song ends"
            else -> "Timer is off"
        }
        Text(status, color = pal.accent, fontSize = 14.sp)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(15, 30, 45, 60, 90).forEach { m -> Chip("$m min", false, pal) { PlayerHolder.startSleep(m) } }
            Chip("End of song", PlayerHolder.sleepAtTrackEnd, pal) { PlayerHolder.sleepAtEndOfTrack() }
        }
        Button(
            onClick = { PlayerHolder.cancelSleep() },
            colors = ButtonDefaults.buttonColors(containerColor = pal.accent, contentColor = pal.onAccent)
        ) { Text("Turn off timer") }
        Text("Volume fades out gently before playback stops.", color = pal.muted, fontSize = 12.sp)
    }
}

@Composable
fun LyricsSheet(
    hasSong: Boolean,
    lyrics: List<LyricLine>,
    active: Int,
    pal: Palette,
    onLoad: () -> Unit,
    onRemove: () -> Unit,
) {
    val state = rememberLazyListState()
    LaunchedEffect(active) {
        if (active >= 0) state.animateScrollToItem((active - 2).coerceAtLeast(0))
    }
    Column(
        Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 36.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text("Lyrics", color = pal.text, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        if (!hasSong) {
            Text("Play a song first, then add its .lrc lyrics file.", color = pal.muted)
        } else if (lyrics.isEmpty()) {
            Text("No lyrics for this song yet. Pick a .lrc file (synced) or a .txt file (plain).", color = pal.muted)
            Button(onClick = onLoad, colors = ButtonDefaults.buttonColors(containerColor = pal.accent, contentColor = pal.onAccent)) {
                Text("Load lyrics file")
            }
        } else {
            LazyColumn(Modifier.fillMaxWidth().height(380.dp), state = state, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                itemsIndexed(lyrics) { i, l ->
                    Text(
                        l.text.ifBlank { "♪" },
                        color = if (i == active) pal.accent else pal.text.copy(alpha = if (active < 0) 0.9f else 0.55f),
                        fontSize = if (i == active) 20.sp else 17.sp,
                        fontWeight = if (i == active) FontWeight.Bold else FontWeight.Normal
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Chip("Replace", false, pal, onLoad)
                Chip("Remove", false, pal, onRemove)
            }
        }
    }
}
