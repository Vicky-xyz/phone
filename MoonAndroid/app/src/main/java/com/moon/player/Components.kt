package com.moon.player

import android.os.SystemClock
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

@Composable
fun GlassCard(pal: Palette, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier.shadow(
            14.dp, RoundedCornerShape(Dimens.CARD),
            ambientColor = pal.glow.copy(alpha = 0.5f), spotColor = pal.glow.copy(alpha = 0.7f)
        ),
        shape = RoundedCornerShape(Dimens.CARD),
        color = pal.panel,
        tonalElevation = 0.dp,
        shadowElevation = 0.dp,
        border = BorderStroke(
            1.dp,
            Brush.linearGradient(
                listOf(
                    Color.White.copy(alpha = if (pal.light) 0.9f else 0.28f),
                    Color.White.copy(alpha = if (pal.light) 0.25f else 0.04f)
                )
            )
        )
    ) {
        Box(Modifier.padding(18.dp)) { content() }
    }
}

@Composable
fun VinylIcon(color: Color, highlight: Color, modifier: Modifier) {
    Canvas(modifier) {
        val c = Offset(size.width / 2f, size.height / 2f)
        val r = size.minDimension / 2f
        drawCircle(color, radius = r * 0.9f, center = c, style = Stroke(r * 0.16f))
        drawCircle(color, radius = r * 0.58f, center = c, alpha = 0.5f, style = Stroke(r * 0.06f))
        drawCircle(color, radius = r * 0.2f, center = c)
        drawArc(
            highlight.copy(alpha = 0.95f), startAngle = -60f, sweepAngle = 45f, useCenter = false,
            topLeft = Offset(c.x - r * 0.74f, c.y - r * 0.74f), size = Size(r * 1.48f, r * 1.48f),
            style = Stroke(r * 0.12f, cap = StrokeCap.Round)
        )
        drawCircle(highlight, radius = r * 0.07f, center = Offset(c.x + r * 0.32f, c.y + r * 0.32f))
    }
}

@Composable
fun RoundIcon(icon: ImageVector, pal: Palette, onClick: () -> Unit) {
    Surface(shape = CircleShape, color = pal.panel, onClick = onClick) {
        Icon(icon, null, tint = pal.accent, modifier = Modifier.padding(10.dp).size(20.dp))
    }
}

@Composable
fun Chip(label: String, selected: Boolean, pal: Palette, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        modifier = Modifier.widthIn(max = 220.dp),
        shape = RoundedCornerShape(50),
        color = if (selected) pal.accent else pal.panel,
        border = BorderStroke(1.dp, if (selected) pal.accent else pal.muted.copy(alpha = .3f))
    ) {
        Text(
            label,
            color = if (selected) pal.onAccent else pal.text,
            fontSize = 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 11.dp)
        )
    }
}

@Composable
fun SleepButton(pal: Palette, onClick: () -> Unit) {
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    val active = PlayerHolder.sleepEndAt > 0
    LaunchedEffect(active) {
        while (active) {
            now = SystemClock.elapsedRealtime()
            delay(1000)
        }
    }
    val on = active || PlayerHolder.sleepAtTrackEnd
    Row(
        Modifier.height(48.dp).clip(CircleShape).clickable(onClick = onClick).padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(Icons.Default.Timer, null, tint = if (on) pal.accent else pal.muted)
        if (active) {
            Text(" " + clock((PlayerHolder.sleepEndAt - now).coerceAtLeast(0)), color = pal.accent, fontSize = 11.sp)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ChipGroup(title: String, options: List<String>, selected: Int, pal: Palette, onSelect: (Int) -> Unit) {
    Label(title, pal)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        options.forEachIndexed { i, n -> Chip(n, selected == i, pal) { onSelect(i) } }
    }
}

@Composable
fun ThemeChip(t: AppTheme, selected: Boolean, pal: Palette, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(16.dp),
        color = t.bg,
        border = BorderStroke(if (selected) 2.dp else 1.dp, if (selected) pal.accent else pal.muted.copy(alpha = 0.35f))
    ) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                listOf(t.surface, t.accent, t.accent2, t.comp1, t.comp2).forEach { c ->
                    Box(Modifier.size(18.dp).clip(CircleShape).background(c).border(0.5.dp, t.text.copy(alpha = 0.25f), CircleShape))
                }
            }
            Text(t.name, color = t.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
fun SettingSlider(title: String, value: Int, max: Int, pal: Palette, min: Int = 0, onChange: (Int) -> Unit) {
    Label(title, pal)
    Slider(
        value = value.toFloat(), onValueChange = { onChange(it.toInt()) }, valueRange = min.toFloat()..max.toFloat(),
        colors = SliderDefaults.colors(
            thumbColor = pal.accent, activeTrackColor = pal.accent, inactiveTrackColor = pal.muted.copy(alpha = .3f)
        )
    )
}

@Composable
fun WallpaperLayer(s: AppSettings, pal: Palette, photo: ImageBitmap?, art: ImageBitmap?) {
    val wp = when (s.wallType) { 1 -> photo; 2 -> art; else -> null }
    if (wp != null) {
        Box(Modifier.fillMaxSize().clipToBounds()) {
            Image(
                wp, null,
                Modifier.fillMaxSize().then(if (s.wallBlur > 0) Modifier.blur(s.wallBlur.dp) else Modifier),
                contentScale = ContentScale.Crop
            )
            Box(Modifier.fillMaxSize().background((if (pal.light) Color.White else Color.Black).copy(alpha = s.wallDim / 100f)))
        }
    }
}

@Composable
fun WallTile(label: String, selected: Boolean, pal: Palette, onClick: () -> Unit, content: @Composable BoxScope.() -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier.clip(RoundedCornerShape(14.dp)).clickable(onClick = onClick)
    ) {
        Box(
            Modifier.size(72.dp, 100.dp).clip(RoundedCornerShape(14.dp))
                .border(if (selected) 2.dp else 1.dp, if (selected) pal.accent else pal.muted.copy(alpha = 0.35f), RoundedCornerShape(14.dp)),
            content = content
        )
        Text(label, color = if (selected) pal.accent else pal.muted, fontSize = 11.sp, maxLines = 1)
    }
}

@Composable
fun FavHeart(fav: Boolean, pal: Palette, onToggle: () -> Unit) {
    val pop = remember { Animatable(1f) }
    LaunchedEffect(fav) {
        if (fav) {
            val e = MotionConfig.spec.exaggeration.coerceAtMost(1.3f)
            pop.snapTo(1f - 0.45f * e)
            pop.animateTo(1f, spring(dampingRatio = 0.28f, stiffness = 260f))
        }
    }
    MotionButton(onTap = onToggle, modifier = Modifier.size(48.dp)) {
        Icon(
            if (fav) Icons.Default.Favorite else Icons.Default.FavoriteBorder, null,
            tint = if (fav) pal.comp2 else pal.muted,
            modifier = Modifier.graphicsLayer { scaleX = pop.value; scaleY = pop.value }
        )
    }
}

@Composable
fun PulseCta(content: @Composable () -> Unit) {
    val t = rememberInfiniteTransition(label = "cta")
    val k = t.animateFloat(
        1f, 1.06f, infiniteRepeatable(tween(1100, easing = Motion.Standard), RepeatMode.Reverse), label = "ctaScale"
    )
    Box(Modifier.graphicsLayer { scaleX = k.value; scaleY = k.value }) { content() }
}

@Composable
fun EndToast(message: String, pal: Palette) {
    Surface(shape = RoundedCornerShape(50), color = pal.accent, shadowElevation = 8.dp) {
        Text(
            message, color = pal.onAccent, fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center, modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp)
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun MiniPlayer(
    title: String,
    artist: String,
    playing: Boolean,
    pal: Palette,
    spin: State<Float>,
    onToggle: () -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onOpen: () -> Unit,
) {
    Surface(
        Modifier.fillMaxWidth().shadow(
            14.dp, RoundedCornerShape(Dimens.CARD),
            ambientColor = pal.glow.copy(alpha = 0.5f), spotColor = pal.glow.copy(alpha = 0.7f)
        ),
        shape = RoundedCornerShape(Dimens.CARD),
        color = pal.panel.copy(alpha = maxOf(pal.panel.alpha, 0.92f)),
        tonalElevation = 0.dp,
        shadowElevation = 0.dp,
        border = BorderStroke(1.dp, Color.White.copy(alpha = if (pal.light) 0.8f else 0.16f))
    ) {
        Row(
            Modifier.clickable(onClick = onOpen).padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            VinylIcon(pal.accent, pal.text, Modifier.size(34.dp).graphicsLayer { rotationZ = spin.value })
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    title, color = pal.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false,
                    modifier = Modifier.fillMaxWidth().basicMarquee(iterations = Int.MAX_VALUE)
                )
                Text(artist, color = pal.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            MotionButton(onTap = onPrev, dir = -1, frequent = true, modifier = Modifier.size(52.dp)) {
                Icon(Icons.Default.SkipPrevious, null, tint = pal.text)
            }
            MotionButton(onTap = onToggle, frequent = true, modifier = Modifier.size(52.dp).clip(CircleShape).background(pal.accent)) {
                Icon(if (playing) Icons.Default.Pause else Icons.Default.PlayArrow, null, tint = pal.onAccent)
            }
            MotionButton(onTap = onNext, dir = 1, frequent = true, modifier = Modifier.size(52.dp)) {
                Icon(Icons.Default.SkipNext, null, tint = pal.text)
            }
        }
    }
}

@Composable
fun CollapsibleSection(title: String, pal: Palette, startOpen: Boolean = false, content: @Composable () -> Unit) {
    var open by remember { mutableStateOf(startOpen) }
    val rot by animateFloatAsState(if (open) 180f else 0f, tween(Motion.SHORT, easing = Motion.Standard), label = "chevron")
    Column {
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable { open = !open }.padding(vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(title, color = pal.muted, fontSize = 12.sp, letterSpacing = 1.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            Icon(Icons.Default.KeyboardArrowDown, null, tint = pal.muted, modifier = Modifier.graphicsLayer { rotationZ = rot })
        }
        AnimatedVisibility(
            visible = open,
            enter = expandVertically(tween(Motion.MEDIUM, easing = Motion.EaseOut)) + fadeIn(tween(Motion.MEDIUM)),
            exit = shrinkVertically(tween(Motion.SHORT, easing = Motion.EaseIn)) + fadeOut(tween(Motion.SHORT))
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(bottom = 8.dp)) { content() }
        }
    }
}

@Composable
fun Label(text: String, pal: Palette) {
    Text(text, color = pal.muted, fontSize = 12.sp, letterSpacing = 1.sp, fontWeight = FontWeight.Bold)
}

@Composable
fun SheetBody(content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
            .padding(start = 20.dp, end = 20.dp, bottom = 36.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) { content() }
}
