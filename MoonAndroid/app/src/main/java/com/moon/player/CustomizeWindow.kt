package com.moon.player

import android.graphics.Bitmap
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

@Composable
fun PreviewScreen(d: AppSettings, p: Palette, photo: ImageBitmap?, art: ImageBitmap?) {
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(p.top, p.bg, p.bg)))) {
        WallpaperLayer(d, p, photo, art)
        Box(
            Modifier.offset(110.dp, (-100).dp).size(300.dp)
                .background(Brush.radialGradient(listOf(p.glow.copy(alpha = 0.38f), Color.Transparent)), CircleShape)
        )
        Box(
            Modifier.align(Alignment.BottomStart).offset((-100).dp, 100.dp).size(280.dp)
                .background(Brush.radialGradient(listOf(p.glow2.copy(alpha = 0.32f), Color.Transparent)), CircleShape)
        )
        Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column {
                Text("MOON", color = p.accent, fontSize = 11.sp, letterSpacing = 3.sp, fontWeight = FontWeight.Bold)
                Text("Your sound, your space.", color = p.text, fontSize = 18.sp, fontWeight = FontWeight.Bold)
            }
            GlassCard(p, Modifier.fillMaxWidth()) {
                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    VinylIcon(p.accent, p.text, Modifier.size(48.dp))
                    Text("Midnight Drive", color = p.text, fontSize = 16.sp, fontWeight = FontWeight.Bold)
                    Text("Local audio", color = p.muted, fontSize = 12.sp)
                    VizView(d, true, p.accent, p.text, p.comp1, p.comp2, Modifier.fillMaxWidth().height(listOf(28, 40, 64, 96)[d.vizHeight.coerceIn(0, 3)].dp))
                }
            }
            GlassCard(p, Modifier.fillMaxWidth()) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Default.SkipPrevious, null, tint = p.text)
                    Box(Modifier.size(40.dp).clip(CircleShape).background(p.accent), contentAlignment = Alignment.Center) {
                        Icon(Icons.Default.PlayArrow, null, tint = p.onAccent)
                    }
                    Icon(Icons.Default.SkipNext, null, tint = p.text)
                    Icon(Icons.Default.Favorite, null, tint = p.comp2)
                }
            }
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(p.panel).padding(10.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                VinylIcon(p.accent, p.text, Modifier.size(26.dp))
                Spacer(Modifier.width(10.dp))
                Column {
                    Text("Neon Rain", color = p.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                    Text("Local audio · Music", color = p.muted, fontSize = 11.sp)
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CustomizeWindow(
    d: AppSettings,
    pal: Palette,
    songColor: Color?,
    art: ImageBitmap?,
    photo: ImageBitmap?,
    onPickPhoto: () -> Unit,
    onRecrop: () -> Unit,
    onApply: () -> Unit,
    onCancel: () -> Unit,
) {
    val dpal = buildPalette(d, songColor)
    var tab by remember { mutableIntStateOf(0) }
    var showMoreViz by remember { mutableStateOf(false) }
    val panelScroll = rememberScrollState()
    LaunchedEffect(tab) { panelScroll.scrollTo(0) }
    val panelH = LocalConfiguration.current.screenHeightDp.dp * 0.36f
    val theme = THEMES[d.palette.coerceIn(0, THEMES.lastIndex)]

    Column(
        Modifier.fillMaxSize().background(pal.bg)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { }
            .statusBarsPadding().navigationBarsPadding()
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = onCancel) { Text("Cancel", color = pal.muted) }
            Text("Customize", color = pal.text, fontSize = 18.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f), textAlign = TextAlign.Center)
            Button(onClick = onApply, colors = ButtonDefaults.buttonColors(containerColor = pal.accent, contentColor = pal.onAccent)) {
                Text("Apply")
            }
        }

        BoxWithConstraints(
            Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
            contentAlignment = Alignment.Center
        ) {
            val k = minOf(maxWidth.value / 300f, maxHeight.value / 465f)
            val baseDensity = LocalDensity.current
            Box(
                Modifier.size((300f * k).dp, (465f * k).dp).clip(RoundedCornerShape(24.dp))
                    .border(1.dp, pal.muted.copy(alpha = 0.4f), RoundedCornerShape(24.dp))
            ) {
                CompositionLocalProvider(LocalDensity provides Density(baseDensity.density * k, baseDensity.fontScale)) {
                    Box(Modifier.size(300.dp, 465.dp)) { PreviewScreen(d, dpal, photo, art) }
                }
            }
        }

        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            listOf("Theme", "Wallpaper", "Adjust", "Effects", "Visualizer").forEachIndexed { i, n ->
                Chip(n, tab == i, pal) { tab = i }
            }
        }

        Column(
            Modifier.fillMaxWidth().height(panelH).verticalScroll(panelScroll)
                .padding(horizontal = 20.dp).padding(bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            when (tab) {
                0 -> {
                    Label("LIGHT", pal)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        THEMES.forEachIndexed { i, t -> if (t.light) ThemeChip(t, d.palette == i, pal) { d.update("palette", i) } }
                    }
                    Label("DARK", pal)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        THEMES.forEachIndexed { i, t -> if (!t.light) ThemeChip(t, d.palette == i, pal) { d.update("palette", i) } }
                    }
                }
                1 -> {
                    Label("SOURCE", pal)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        WallTile("Gradient", d.wallType == 0, pal, { d.update("walltype", 0) }) {
                            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(lerp(theme.bg, wallTint(theme, d.wallpaper), 0.65f), theme.bg))))
                        }
                        WallTile("My photo", d.wallType == 1, pal, { if (photo == null) onPickPhoto() else d.update("walltype", 1) }) {
                            if (photo != null) Image(photo, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                            else Text("+", color = pal.muted, fontSize = 28.sp, modifier = Modifier.align(Alignment.Center))
                        }
                        WallTile("Album art", d.wallType == 2, pal, { d.update("walltype", 2) }) {
                            if (art != null) Image(art, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                            else Text("play a song first", color = pal.muted, fontSize = 10.sp, textAlign = TextAlign.Center, modifier = Modifier.align(Alignment.Center).padding(4.dp))
                        }
                    }
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Chip("Choose and crop photo…", false, pal, onPickPhoto)
                        if (photo != null) Chip("Crop again", false, pal, onRecrop)
                    }
                    Label("GRADIENT STYLE", pal)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        WALLS.forEachIndexed { i, w ->
                            WallTile(w.name, d.wallpaper == i, pal, { d.update("wallpaper", i); d.update("walltype", 0) }) {
                                Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(lerp(theme.bg, wallTint(theme, i), 0.65f), theme.bg))))
                            }
                        }
                    }
                }
                2 -> {
                    SettingSlider("WALLPAPER BLUR  ${d.wallBlur}", d.wallBlur, 30, pal) { d.update("wallblur", it) }
                    Text("Blur needs Android 12 or newer.", color = pal.muted, fontSize = 12.sp)
                    SettingSlider("WALLPAPER DIMMING  ${d.wallDim}%", d.wallDim, 80, pal) { d.update("walldim", it) }
                    SettingSlider("GLASS TRANSPARENCY  ${d.glass}%", d.glass, 100, pal) { d.update("glass", it) }
                }
                3 -> {
                    ChipGroup("SONG-COLORED SHADOW AND GLOW", listOf("Off", "On"), d.songGlow, pal) { d.update("songglow", it) }
                    ChipGroup("ACCENT FOLLOWS THE SONG", listOf("Off", "On"), d.dynAccent, pal) { d.update("dynaccent", it) }
                    ChipGroup("PAGE COLOR SHIFT (favorites, playlists, folders)", listOf("Off", "On"), d.pageTint, pal) { d.update("pagetint", it) }
                    ChipGroup("SPINNING DISC ON THE PLAYING SONG", listOf("Off", "On"), d.spin, pal) { d.update("spin", it) }
                    ChipGroup("MOTION (how much things bounce)", listOf("Calm", "Balanced", "Playful"), d.motion, pal) { d.update("motion", it) }
                    Text("Calm keeps everyday actions subtle and turns off list animations. Playful adds bigger bounce and overshoot.", color = pal.muted, fontSize = 12.sp)
                }
                else -> {
                    ChipGroup("STYLE", VIZ_NAMES, d.visualizer, pal) { d.update("visualizer", it) }
                    ChipGroup("COLOR", listOf("Accent", "Palette mix", "Neutral", "Gradient"), d.vizColor, pal) { d.update("vizcolor", it) }
                    Chip(if (showMoreViz) "Fewer options" else "More options", showMoreViz, pal) { showMoreViz = !showMoreViz }
                    AnimatedVisibility(
                        visible = showMoreViz,
                        enter = expandVertically(tween(Motion.MEDIUM, easing = Motion.EaseOut)) + fadeIn(tween(Motion.MEDIUM)),
                        exit = shrinkVertically(tween(Motion.SHORT, easing = Motion.EaseIn)) + fadeOut(tween(Motion.SHORT))
                    ) {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            ChipGroup("BARS", listOf("16", "24", "32", "48"), listOf(16, 24, 32, 48).indexOf(d.vizBars).coerceAtLeast(0), pal) {
                                d.update("vizbars", listOf(16, 24, 32, 48)[it])
                            }
                            ChipGroup("SENSITIVITY", listOf("Low", "Medium", "High"), d.vizSens, pal) { d.update("vizsens", it) }
                            ChipGroup("HEIGHT", listOf("Compact", "Normal", "Tall", "Big"), d.vizHeight, pal) { d.update("vizheight", it) }
                            ChipGroup("BAR WIDTH", listOf("Thin", "Normal", "Thick"), d.vizThick, pal) { d.update("vizthick", it) }
                            ChipGroup("BAR SHAPE", listOf("Rounded", "Square"), d.vizShape, pal) { d.update("vizshape", it) }
                            ChipGroup("MIRROR (bass in the middle)", listOf("Off", "On"), d.vizMirror, pal) { d.update("vizmirror", it) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun CropScreen(bmp: Bitmap, screenAspect: Float, onCancel: () -> Unit, onDone: (Int, Int, Int, Int) -> Unit) {
    val density = LocalDensity.current
    val image = remember(bmp) { bmp.asImageBitmap() }
    var scale by remember(bmp) { mutableFloatStateOf(1f) }
    var offX by remember(bmp) { mutableFloatStateOf(0f) }
    var offY by remember(bmp) { mutableFloatStateOf(0f) }
    var releaseTick by remember(bmp) { mutableIntStateOf(0) }
    val settle = remember(bmp) { mutableStateOf<Job?>(null) }
    val cropScope = rememberCoroutineScope()

    Column(
        Modifier.fillMaxSize().background(Color.Black)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { }
            .statusBarsPadding().navigationBarsPadding()
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = onCancel) { Text("Cancel", color = Color.White) }
            Text("Crop wallpaper", color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f), textAlign = TextAlign.Center)
            Spacer(Modifier.width(64.dp))
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val maxWpx = with(density) { maxWidth.toPx() }
            val maxHpx = with(density) { maxHeight.toPx() }
            val fitsWidth = maxWpx * 0.9f * screenAspect <= maxHpx * 0.74f
            val fw = if (fitsWidth) maxWpx * 0.9f else maxHpx * 0.74f / screenAspect
            val fh = fw * screenAspect
            val s0 = maxOf(fw / bmp.width, fh / bmp.height)
            val dispW = bmp.width * s0 * scale
            val dispH = bmp.height * s0 * scale

            LaunchedEffect(releaseTick) {
                if (releaseTick > 0) {
                    settle.value = cropScope.launch {
                        val target = scale.coerceIn(1f, 6f)
                        val mx = ((bmp.width * s0 * target - fw) / 2f).coerceAtLeast(0f)
                        val my = ((bmp.height * s0 * target - fh) / 2f).coerceAtLeast(0f)
                        val spec = spring<Float>(dampingRatio = 0.62f, stiffness = Spring.StiffnessLow)
                        launch { animate(scale, target, animationSpec = spec) { v, _ -> scale = v } }
                        launch { animate(offX, offX.coerceIn(-mx, mx), animationSpec = spec) { v, _ -> offX = v } }
                        launch { animate(offY, offY.coerceIn(-my, my), animationSpec = spec) { v, _ -> offY = v } }
                    }
                }
            }

            Box(
                Modifier.fillMaxSize().pointerInput(fw, fh, s0) {
                    awaitPointerEventScope {
                        while (true) {
                            awaitFirstDown(requireUnconsumed = false)
                            settle.value?.cancel()
                            do {
                                val event = awaitPointerEvent()
                                val zoom = event.calculateZoom()
                                val pan = event.calculatePan()
                                val ns = (scale * zoom).coerceIn(0.85f, 7f)
                                val mx = ((bmp.width * s0 * ns - fw) / 2f).coerceAtLeast(0f)
                                val my = ((bmp.height * s0 * ns - fh) / 2f).coerceAtLeast(0f)
                                val overX = (kotlin.math.abs(offX) - mx).coerceAtLeast(0f)
                                val overY = (kotlin.math.abs(offY) - my).coerceAtLeast(0f)
                                scale = ns
                                offX += pan.x / (1f + overX / 90f)
                                offY += pan.y / (1f + overY / 90f)
                                event.changes.forEach { if (it.positionChanged()) it.consume() }
                            } while (event.changes.any { it.pressed })
                            releaseTick += 1
                        }
                    }
                },
                contentAlignment = Alignment.Center
            ) {
                Box(
                    Modifier.size(with(density) { fw.toDp() }, with(density) { fh.toDp() })
                        .clipToBounds().border(2.dp, Color.White),
                    contentAlignment = Alignment.Center
                ) {
                    Image(
                        image, null,
                        Modifier.requiredSize(with(density) { dispW.toDp() }, with(density) { dispH.toDp() })
                            .graphicsLayer {
                                translationX = offX
                                translationY = offY
                            },
                        contentScale = ContentScale.FillBounds
                    )
                }
            }
            Text(
                "Drag to move  ·  pinch to zoom", color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp,
                modifier = Modifier.align(Alignment.TopCenter).padding(top = 6.dp)
            )
            Row(
                Modifier.align(Alignment.BottomCenter).padding(bottom = 14.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                TextButton(onClick = { scale = 1f; offX = 0f; offY = 0f }) { Text("Reset", color = Color.White) }
                Button(onClick = {
                    val f = 1f / (s0 * scale)
                    val x0 = (dispW / 2f - fw / 2f - offX) * f
                    val y0 = (dispH / 2f - fh / 2f - offY) * f
                    onDone(x0.toInt(), y0.toInt(), (fw * f).toInt(), (fh * f).toInt())
                }) { Text("Done") }
            }
        }
    }
}
