package com.moon.player

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

object Motion {
    const val FAST = 120
    const val SHORT = 200
    const val MEDIUM = 300
    const val LONG = 400

    val Standard = CubicBezierEasing(0.4f, 0f, 0.2f, 1f)
    val EaseOut = CubicBezierEasing(0f, 0f, 0.2f, 1f)
    val EaseIn = CubicBezierEasing(0.4f, 0f, 1f, 1f)
}

object Dimens {
    val CARD = 28.dp
    val ROW = 18.dp
}

class MotionSpec(val exaggeration: Float, val stagger: Boolean)

object MotionConfig {
    var spec by mutableStateOf(MotionSpec(1f, true))
}

fun motionFor(level: Int): MotionSpec = when (level) {
    0 -> MotionSpec(0.35f, false)
    2 -> MotionSpec(1.6f, true)
    else -> MotionSpec(1f, true)
}

private class JobBox { var job: Job? = null }

@Composable
fun MotionButton(
    onTap: () -> Unit,
    modifier: Modifier = Modifier,
    dir: Int = 0,
    frequent: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val ex = (if (frequent) 0.6f else 1f) * MotionConfig.spec.exaggeration
    val scope = rememberCoroutineScope()
    val sx = remember { Animatable(1f) }
    val sy = remember { Animatable(1f) }
    val tx = remember { Animatable(0f) }
    val box = remember { JobBox() }
    val click by rememberUpdatedState(onTap)

    Box(
        modifier
            .graphicsLayer {
                scaleX = sx.value
                scaleY = sy.value
                translationX = tx.value * density
            }
            .pointerInput(ex, dir) {
                detectTapGestures(
                    onPress = {
                        box.job?.cancel()
                        box.job = scope.launch {
                            launch { sx.animateTo(1f + 0.10f * ex, tween(90, easing = Motion.EaseOut)) }
                            launch { sy.animateTo(1f - 0.10f * ex, tween(90, easing = Motion.EaseOut)) }
                            if (dir != 0) launch { tx.animateTo(-dir * 5f * ex, tween(90, easing = Motion.EaseOut)) }
                        }
                        val completed = tryAwaitRelease()
                        box.job?.cancel()
                        box.job = scope.launch {
                            val settle = spring<Float>(dampingRatio = 0.35f, stiffness = Spring.StiffnessMedium)
                            launch { sx.animateTo(1f, settle) }
                            launch { sy.animateTo(1f, settle) }
                            if (dir != 0) {
                                if (completed) tx.animateTo(dir * 9f * ex, tween(80, easing = Motion.EaseOut))
                                tx.animateTo(0f, spring(dampingRatio = 0.4f, stiffness = Spring.StiffnessMedium))
                            }
                        }
                    },
                    onTap = { click() }
                )
            }
            .semantics(mergeDescendants = true) {
                role = Role.Button
                onClick { click(); true }
            },
        contentAlignment = Alignment.Center,
        content = content
    )
}

@Composable
fun Modifier.staggerIn(index: Int, key: String, seen: MutableSet<String>, enabled: Boolean): Modifier {
    val firstTime = remember { enabled && key !in seen }
    val progress = remember { Animatable(if (firstTime) 0f else 1f) }
    LaunchedEffect(Unit) {
        if (firstTime) {
            seen.add(key)
            delay((index.coerceAtMost(12) * 45).toLong())
            progress.animateTo(1f, tween(Motion.MEDIUM, easing = Motion.EaseOut))
        }
    }
    return this.graphicsLayer {
        alpha = progress.value
        translationY = (1f - progress.value) * 24.dp.toPx()
    }
}

@Composable
fun rememberSpin(playing: Boolean, enabled: Boolean): State<Float> {
    val angle = remember { mutableFloatStateOf(0f) }
    val speed = remember { Animatable(0f) }
    val on = playing && enabled
    LaunchedEffect(on) {
        if (on) speed.animateTo(110f, tween(700, easing = Motion.Standard))
        else speed.animateTo(0f, tween(1100, easing = Motion.EaseOut))
    }
    LaunchedEffect(Unit) {
        while (true) {
            if (speed.value <= 0.01f) snapshotFlow { speed.value }.first { it > 0.01f }
            var last = withFrameNanos { it }
            while (speed.value > 0.01f) {
                val now = withFrameNanos { it }
                angle.floatValue = (angle.floatValue + speed.value * (now - last) / 1_000_000_000f) % 360f
                last = now
            }
        }
    }
    return angle
}
