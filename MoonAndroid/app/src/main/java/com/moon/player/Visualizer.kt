package com.moon.player

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.dp
import kotlin.math.sin

/** 4-style visualizer (Bars, Wave, Dots, Pulse); pauses infinite animation when playback is paused. */
@Composable
fun VizView(
    s: AppSettings,
    playing: Boolean,
    color: Color,
    alt: Color,
    c1: Color,
    c2: Color,
    modifier: Modifier,
) {
    val phase = if (playing) {
        val t = rememberInfiniteTransition(label = "viz")
        val p by t.animateFloat(
            0f, (2 * Math.PI).toFloat(),
            infiniteRepeatable(tween(2600, easing = LinearEasing)),
            label = "phase"
        )
        p
    } else 0f

    val amp by animateFloatAsState(if (playing) 1f else 0.1f, tween(500), label = "amp")
    val style = s.visualizer
    val reactive = s.reactive == 1
    val sens = listOf(0.7f, 1f, 1.4f)[s.vizSens.coerceIn(0, 2)]
    val n = s.vizBars
    val mirror = s.vizMirror == 1

    Canvas(modifier) {
        val levels = if (reactive && playing) PlayerHolder.vizLevels else null
        val w = size.width
        val h = size.height
        fun a(i: Int, cnt: Int, speed: Float): Float {
            val raw = if (levels != null) levels[(i * levels.size / cnt).coerceIn(0, levels.size - 1)]
            else (0.1f + 0.9f * (0.5f + 0.5f * sin(phase * speed + i * 0.8f))) * amp
            return (raw * sens).coerceIn(0f, 1f)
        }
        fun colorAt(i: Int, cnt: Int): Color = when (s.vizColor) {
            1 -> {
                val stops = listOf(color, c1, c2, color)
                val pos = (i.toFloat() / cnt) * 3f
                val k = pos.toInt().coerceIn(0, 2)
                lerp(stops[k], stops[k + 1], pos - k)
            }
            2 -> alt
            3 -> lerp(color, c1, i.toFloat() / cnt)
            else -> color
        }
        when (style) {
            1 -> {
                val path = Path()
                val steps = 60
                for (i in 0..steps) {
                    val x = w * i / steps
                    val src = if (mirror) kotlin.math.abs(i - steps / 2) * 2 else i
                    val v = a(src, steps + 1, 1f)
                    val y = h / 2 + sin(phase * 2f + i * 0.28f) * h * 0.45f * v
                    if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
                }
                val brush = Brush.horizontalGradient(listOf(colorAt(0, 3), colorAt(1, 3), colorAt(2, 3)))
                drawPath(path, brush, style = Stroke(width = 4.dp.toPx(), cap = StrokeCap.Round))
            }
            2 -> {
                val cnt = (n / 2).coerceAtLeast(8)
                val gap = w / cnt
                for (i in 0 until cnt) {
                    val src = if (mirror) kotlin.math.abs(i - cnt / 2) * 2 else i
                    val v = a(src, cnt, 1f + (i % 4) * 0.5f)
                    drawCircle(
                        colorAt(i, cnt).copy(alpha = (0.35f + 0.65f * v).coerceIn(0f, 1f)),
                        radius = (2f + 7f * v).dp.toPx(),
                        center = Offset(gap * i + gap / 2f, h / 2f)
                    )
                }
            }
            3 -> {
                val bass = if (levels != null) (levels.take(6).average().toFloat() * sens).coerceIn(0f, 1f) else amp * 0.5f
                for (k in 0 until 3) {
                    val f = ((phase / (2f * Math.PI.toFloat())) + k / 3f) % 1f
                    drawCircle(
                        colorAt(k, 3).copy(alpha = ((1f - f) * 0.7f * (0.3f + 0.7f * maxOf(bass, amp * 0.4f))).coerceIn(0f, 1f)),
                        radius = h * (0.1f + 0.5f * f) * (0.8f + 0.6f * bass),
                        center = Offset(w / 2f, h / 2f),
                        style = Stroke(width = 2.dp.toPx())
                    )
                }
            }
            else -> {
                val slot = w / n
                val bw = slot * listOf(0.35f, 0.6f, 0.85f)[s.vizThick.coerceIn(0, 2)]
                val half = n / 2
                for (i in 0 until n) {
                    val v = if (mirror) {
                        val j = if (i < half) half - 1 - i else i - half
                        a(j, half, 1f + (j % 5) * 0.7f)
                    } else {
                        a(i, n, 1f + (i % 5) * 0.7f)
                    }
                    val bh = h * (0.08f + 0.92f * v).coerceIn(0f, 1f)
                    drawRoundRect(
                        colorAt(i, n).copy(alpha = .9f),
                        topLeft = Offset(i * slot + (slot - bw) / 2f, (h - bh) / 2f),
                        size = Size(bw, bh),
                        cornerRadius = if (s.vizShape == 1) CornerRadius(0f, 0f) else CornerRadius(bw / 2f)
                    )
                }
            }
        }
    }
}
