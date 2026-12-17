package com.ecosystemku.costumestudio.gl

import android.opengl.GLSurfaceView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.viewinterop.AndroidView
import com.ecosystemku.costumestudio.model.CostumeItem
import kotlin.math.cos
import kotlin.math.sin

@Composable
fun Live2DPreviewView(
    renderer: Live2DPreviewRenderer,
    camera: CameraState,
    selectedItem: CostumeItem?,
    showGizmo: Boolean,
    onCameraChange: (CameraState) -> Unit,
    onTransformSelectedItem: (dxModel: Float, dyModel: Float, scaleFactor: Float, rotationDeltaDeg: Float) -> Unit,
    modifier: Modifier = Modifier
) {
    var viewW by remember { mutableIntStateOf(1) }
    var viewH by remember { mutableIntStateOf(1) }

    val latestCamera by rememberUpdatedState(camera)
    val latestSelected by rememberUpdatedState(selectedItem)
    val latestOnCamera by rememberUpdatedState(onCameraChange)
    val latestOnTransform by rememberUpdatedState(onTransformSelectedItem)

    Box(
        modifier = modifier
            .onSizeChanged {
                viewW = it.width.coerceAtLeast(1)
                viewH = it.height.coerceAtLeast(1)
            }
            .pointerInput(Unit) {
                detectTransformGestures { _, pan, zoom, rotation ->
                    val cam = latestCamera
                    val vt = Live2DPreviewRenderer.computeTransform(
                        renderer.lastCanvasHeight,
                        viewW,
                        viewH,
                        cam
                    )
                    val dxModel = (pan.x * 2f / viewW) / vt.sx
                    val dyModel = (-pan.y * 2f / viewH) / vt.sy

                    val item = latestSelected
                    if (item != null) {
                        latestOnTransform(dxModel, dyModel, zoom, rotation)
                    } else {
                        val nextZoom = (cam.zoom * zoom).coerceIn(0.35f, 4.0f)
                        latestOnCamera(
                            cam.copy(
                                zoom = nextZoom,
                                panX = cam.panX - dxModel,
                                panY = cam.panY - dyModel
                            )
                        )
                    }
                }
            }
    ) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                GLSurfaceView(ctx).apply {
                    setEGLContextClientVersion(3)
                    setEGLConfigChooser(8, 8, 8, 8, 0, 0)
                    setRenderer(renderer)
                    renderMode = GLSurfaceView.RENDERMODE_CONTINUOUSLY
                }
            }
        )

        if (showGizmo && selectedItem != null) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val vt = Live2DPreviewRenderer.computeTransform(
                    renderer.lastCanvasHeight,
                    viewW,
                    viewH,
                    camera
                )
                val t = selectedItem.transform
                val halfW = 140f * t.scaleX
                val halfH = 140f * t.scaleY
                val rad = Math.toRadians(t.rotationDeg.toDouble())
                val cosR = cos(rad).toFloat()
                val sinR = sin(rad).toFloat()

                fun toScreen(lx: Float, ly: Float): Offset {
                    val mx = t.centerX + lx * cosR - ly * sinR
                    val my = t.centerY + lx * sinR + ly * cosR
                    val sx = ((mx * vt.sx + vt.ox) + 1f) * 0.5f * size.width
                    val sy = (1f - (my * vt.sy + vt.oy)) * 0.5f * size.height
                    return Offset(sx, sy)
                }

                val p0 = toScreen(-halfW, halfH)
                val p1 = toScreen(halfW, halfH)
                val p2 = toScreen(halfW, -halfH)
                val p3 = toScreen(-halfW, -halfH)
                val center = toScreen(0f, 0f)

                val path = Path().apply {
                    moveTo(p0.x, p0.y)
                    lineTo(p1.x, p1.y)
                    lineTo(p2.x, p2.y)
                    lineTo(p3.x, p3.y)
                    close()
                }
                drawPath(path, color = Color(0xFF64B5F6), style = Stroke(width = 3f))
                for (pt in listOf(p0, p1, p2, p3)) {
                    drawCircle(color = Color.White, radius = 8f, center = pt)
                    drawCircle(color = Color(0xFF1E88E5), radius = 5f, center = pt)
                }
                drawCircle(color = Color(0xFFFFB74D), radius = 7f, center = center)
            }
        }
    }
}
