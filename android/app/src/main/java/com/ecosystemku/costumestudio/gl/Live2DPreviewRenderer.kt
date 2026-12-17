package com.ecosystemku.costumestudio.gl

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.opengl.GLES30
import android.opengl.GLSurfaceView
import com.ecosystemku.costumestudio.core.FrameDrawable
import com.ecosystemku.costumestudio.core.FramePacket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.nio.ShortBuffer
import java.util.concurrent.atomic.AtomicReference
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10
import kotlin.math.max

data class CameraState(
    val zoom: Float = 1.0f,
    val panX: Float = 0f,
    val panY: Float = 0f
)

class Live2DPreviewRenderer(
    private val frameProvider: (dtSeconds: Float) -> FramePacket?
) : GLSurfaceView.Renderer {

    private var program = 0
    private var uScaleLoc = 0
    private var uOffsetLoc = 0
    private var uTextureLoc = 0
    private var uMaskTexLoc = 0
    private var uViewportSizeLoc = 0
    private var uOpacityLoc = 0
    private var uBlendModeLoc = 0
    private var uUseMaskLoc = 0
    private var uInvertMaskLoc = 0
    private var uMaskPassLoc = 0

    private var viewWidth = 1
    private var viewHeight = 1
    private var maskFbo = 0
    private var maskTex = 0

    private val textureIds = mutableMapOf<Int, Int>()
    private val latestBasePaths = AtomicReference<List<String>>(emptyList())
    private val latestCustomPngs = AtomicReference<List<ByteArray>>(emptyList())
    private val pendingBasePaths = AtomicReference<List<String>?>(null)
    private val pendingCustomPngs = AtomicReference<List<ByteArray>?>(null)
    @Volatile
    private var baseTextureCount = 1

    @Volatile
    var camera = CameraState()

    @Volatile
    var lastCanvasHeight: Float = 4500f
        private set

    private var lastFrameNs = 0L
    private var reusablePosBuf: FloatBuffer = allocateFloatBuf(4096)
    private var reusableUvBuf: FloatBuffer = allocateFloatBuf(4096)
    private var reusableIdxBuf: ShortBuffer = allocateShortBuf(8192)

    fun setBaseTextures(paths: List<String>) {
        baseTextureCount = max(1, paths.size)
        latestBasePaths.set(paths)
        pendingBasePaths.set(paths)
    }

    fun setCustomAtlasPages(pngPages: List<ByteArray>) {
        latestCustomPngs.set(pngPages)
        pendingCustomPngs.set(pngPages)
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        GLES30.glClearColor(0.08f, 0.09f, 0.11f, 1.0f)
        GLES30.glEnable(GLES30.GL_BLEND)
        program = buildProgram(VERTEX_SHADER, FRAGMENT_SHADER)
        uScaleLoc = GLES30.glGetUniformLocation(program, "uScale")
        uOffsetLoc = GLES30.glGetUniformLocation(program, "uOffset")
        uTextureLoc = GLES30.glGetUniformLocation(program, "uTexture")
        uMaskTexLoc = GLES30.glGetUniformLocation(program, "uMaskTex")
        uViewportSizeLoc = GLES30.glGetUniformLocation(program, "uViewportSize")
        uOpacityLoc = GLES30.glGetUniformLocation(program, "uOpacity")
        uBlendModeLoc = GLES30.glGetUniformLocation(program, "uBlendMode")
        uUseMaskLoc = GLES30.glGetUniformLocation(program, "uUseMask")
        uInvertMaskLoc = GLES30.glGetUniformLocation(program, "uInvertMask")
        uMaskPassLoc = GLES30.glGetUniformLocation(program, "uMaskPass")
        textureIds.clear()
        maskFbo = 0
        maskTex = 0
        // Re-upload cached textures whenever EGL context is recreated (e.g. after returning from picker).
        latestBasePaths.get().takeIf { it.isNotEmpty() }?.let { pendingBasePaths.set(it) }
        latestCustomPngs.get().takeIf { it.isNotEmpty() }?.let { pendingCustomPngs.set(it) }
        lastFrameNs = System.nanoTime()
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        viewWidth = max(1, width)
        viewHeight = max(1, height)
        GLES30.glViewport(0, 0, viewWidth, viewHeight)
        recreateMaskFbo()
    }

    override fun onDrawFrame(gl: GL10?) {
        uploadPendingTextures()

        val now = System.nanoTime()
        val dt = if (lastFrameNs == 0L) 0.016f else ((now - lastFrameNs) / 1e9f).coerceIn(0.001f, 0.05f)
        lastFrameNs = now

        val packet = frameProvider(dt)
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
        GLES30.glViewport(0, 0, viewWidth, viewHeight)
        GLES30.glClearColor(0.08f, 0.09f, 0.11f, 1.0f)
        GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)

        if (packet == null || packet.drawables.isEmpty()) return
        val ppu = if (packet.pixelsPerUnit > 1e-4f) packet.pixelsPerUnit else 1f
        lastCanvasHeight = max(1e-3f, packet.canvasHeight / ppu)

        val (sx, sy, ox, oy) = computeTransform(lastCanvasHeight, viewWidth, viewHeight, camera)

        GLES30.glUseProgram(program)
        GLES30.glUniform2f(uScaleLoc, sx, sy)
        GLES30.glUniform2f(uOffsetLoc, ox, oy)
        GLES30.glUniform2f(uViewportSizeLoc, viewWidth.toFloat(), viewHeight.toFloat())
        GLES30.glUniform1i(uTextureLoc, 0)
        GLES30.glUniform1i(uMaskTexLoc, 1)

        GLES30.glEnableVertexAttribArray(0)
        GLES30.glEnableVertexAttribArray(1)

        var lastMaskKey: String? = null

        for (d in packet.drawables) {
            val texId = textureIds[d.textureIndex] ?: continue

            if (d.maskIndices.isNotEmpty() && maskFbo != 0) {
                val maskKey = d.maskIndices.joinToString(",")
                if (maskKey != lastMaskKey) {
                    renderMaskPass(d.maskIndices, packet.maskGeometries)
                    lastMaskKey = maskKey
                    GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
                    GLES30.glViewport(0, 0, viewWidth, viewHeight)
                }
                GLES30.glActiveTexture(GLES30.GL_TEXTURE1)
                GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, maskTex)
                GLES30.glUniform1i(uUseMaskLoc, 1)
                GLES30.glUniform1i(uInvertMaskLoc, if ((d.flags and 8) != 0) 1 else 0)
            } else {
                GLES30.glUniform1i(uUseMaskLoc, 0)
                GLES30.glUniform1i(uInvertMaskLoc, 0)
            }

            GLES30.glUniform1i(uMaskPassLoc, 0)
            GLES30.glUniform1f(uOpacityLoc, d.opacity.coerceIn(0f, 1f))

            val blendMode = when {
                (d.flags and 1) != 0 -> {
                    GLES30.glBlendFuncSeparate(GLES30.GL_ONE, GLES30.GL_ONE, GLES30.GL_ZERO, GLES30.GL_ONE)
                    1
                }
                (d.flags and 2) != 0 -> {
                    GLES30.glBlendFuncSeparate(
                        GLES30.GL_DST_COLOR,
                        GLES30.GL_ONE_MINUS_SRC_ALPHA,
                        GLES30.GL_ZERO,
                        GLES30.GL_ONE
                    )
                    2
                }
                else -> {
                    GLES30.glBlendFuncSeparate(
                        GLES30.GL_ONE,
                        GLES30.GL_ONE_MINUS_SRC_ALPHA,
                        GLES30.GL_ONE,
                        GLES30.GL_ONE_MINUS_SRC_ALPHA
                    )
                    0
                }
            }
            GLES30.glUniform1i(uBlendModeLoc, blendMode)

            if ((d.flags and 4) != 0) {
                GLES30.glDisable(GLES30.GL_CULL_FACE)
            } else {
                GLES30.glDisable(GLES30.GL_CULL_FACE)
            }

            GLES30.glActiveTexture(GLES30.GL_TEXTURE0)
            GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, texId)
            drawMesh(d)
        }

        GLES30.glDisableVertexAttribArray(0)
        GLES30.glDisableVertexAttribArray(1)
    }

    private fun renderMaskPass(maskIds: IntArray, maskMap: Map<Int, FrameDrawable>) {
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, maskFbo)
        GLES30.glViewport(0, 0, viewWidth, viewHeight)
        GLES30.glClearColor(0f, 0f, 0f, 0f)
        GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)
        GLES30.glBlendFunc(GLES30.GL_ONE, GLES30.GL_ONE)
        GLES30.glUniform1i(uMaskPassLoc, 1)
        GLES30.glUniform1i(uUseMaskLoc, 0)

        for (mId in maskIds) {
            val maskDrawable = maskMap[mId] ?: continue
            val texId = textureIds[maskDrawable.textureIndex] ?: continue
            GLES30.glActiveTexture(GLES30.GL_TEXTURE0)
            GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, texId)
            drawMesh(maskDrawable)
        }
    }

    private fun drawMesh(d: FrameDrawable) {
        if (d.vertexCount <= 0 || d.indexCount <= 0) return
        ensureBuffers(d.positionsXy.size, d.indices.size)
        reusablePosBuf.clear()
        reusablePosBuf.put(d.positionsXy)
        reusablePosBuf.position(0)

        reusableUvBuf.clear()
        reusableUvBuf.put(d.uvs)
        reusableUvBuf.position(0)

        reusableIdxBuf.clear()
        reusableIdxBuf.put(d.indices)
        reusableIdxBuf.position(0)

        GLES30.glVertexAttribPointer(0, 2, GLES30.GL_FLOAT, false, 0, reusablePosBuf)
        GLES30.glVertexAttribPointer(1, 2, GLES30.GL_FLOAT, false, 0, reusableUvBuf)
        GLES30.glDrawElements(GLES30.GL_TRIANGLES, d.indexCount, GLES30.GL_UNSIGNED_SHORT, reusableIdxBuf)
    }

    private fun ensureBuffers(floatCount: Int, shortCount: Int) {
        if (reusablePosBuf.capacity() < floatCount) {
            reusablePosBuf = allocateFloatBuf(floatCount * 2)
            reusableUvBuf = allocateFloatBuf(floatCount * 2)
        }
        if (reusableIdxBuf.capacity() < shortCount) {
            reusableIdxBuf = allocateShortBuf(shortCount * 2)
        }
    }

    private fun uploadPendingTextures() {
        val opts = BitmapFactory.Options().apply {
            inPremultiplied = false
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        pendingBasePaths.getAndSet(null)?.let { paths ->
            paths.forEachIndexed { idx, path ->
                BitmapFactory.decodeFile(path, opts)?.let { bmp ->
                    uploadBitmapToSlot(idx, bmp)
                    bmp.recycle()
                }
            }
        }
        pendingCustomPngs.getAndSet(null)?.let { pages ->
            // Clear stale custom slots above baseTextureCount
            val staleKeys = textureIds.keys.filter { it >= baseTextureCount + pages.size }
            for (k in staleKeys) {
                textureIds.remove(k)?.let { id -> GLES30.glDeleteTextures(1, intArrayOf(id), 0) }
            }
            pages.forEachIndexed { idx, bytes ->
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)?.let { bmp ->
                    uploadBitmapToSlot(baseTextureCount + idx, bmp)
                    bmp.recycle()
                }
            }
        }
    }

    private fun uploadBitmapToSlot(slot: Int, bitmap: Bitmap) {
        val existing = textureIds[slot]
        val texId = if (existing != null) {
            existing
        } else {
            val arr = IntArray(1)
            GLES30.glGenTextures(1, arr, 0)
            textureIds[slot] = arr[0]
            arr[0]
        }
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, texId)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)
        val pixelBuf = ByteBuffer.allocateDirect(bitmap.byteCount)
        bitmap.copyPixelsToBuffer(pixelBuf)
        pixelBuf.position(0)
        GLES30.glPixelStorei(GLES30.GL_UNPACK_ALIGNMENT, 1)
        GLES30.glTexImage2D(
            GLES30.GL_TEXTURE_2D,
            0,
            GLES30.GL_RGBA,
            bitmap.width,
            bitmap.height,
            0,
            GLES30.GL_RGBA,
            GLES30.GL_UNSIGNED_BYTE,
            pixelBuf
        )
    }

    private fun recreateMaskFbo() {
        if (maskFbo != 0) {
            GLES30.glDeleteFramebuffers(1, intArrayOf(maskFbo), 0)
            maskFbo = 0
        }
        if (maskTex != 0) {
            GLES30.glDeleteTextures(1, intArrayOf(maskTex), 0)
            maskTex = 0
        }
        val fbos = IntArray(1)
        val texs = IntArray(1)
        GLES30.glGenFramebuffers(1, fbos, 0)
        GLES30.glGenTextures(1, texs, 0)
        maskFbo = fbos[0]
        maskTex = texs[0]

        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, maskTex)
        GLES30.glTexImage2D(
            GLES30.GL_TEXTURE_2D,
            0,
            GLES30.GL_RGBA8,
            viewWidth,
            viewHeight,
            0,
            GLES30.GL_RGBA,
            GLES30.GL_UNSIGNED_BYTE,
            null
        )
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)

        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, maskFbo)
        GLES30.glFramebufferTexture2D(
            GLES30.GL_FRAMEBUFFER,
            GLES30.GL_COLOR_ATTACHMENT0,
            GLES30.GL_TEXTURE_2D,
            maskTex,
            0
        )
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
    }

    companion object {
        data class ViewTransform(val sx: Float, val sy: Float, val ox: Float, val oy: Float)

        fun computeTransform(
            canvasHeight: Float,
            viewWidth: Int,
            viewHeight: Int,
            camera: CameraState
        ): ViewTransform {
            val aspect = viewWidth.toFloat() / max(1, viewHeight).toFloat()
            val scaleY = (1.85f * camera.zoom) / max(1e-3f, canvasHeight)
            val sy = -scaleY
            val sx = scaleY / aspect
            val ox = -camera.panX * sx
            val oy = -camera.panY * sy
            return ViewTransform(sx, sy, ox, oy)
        }

        private fun allocateFloatBuf(count: Int): FloatBuffer =
            ByteBuffer.allocateDirect(count * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()

        private fun allocateShortBuf(count: Int): ShortBuffer =
            ByteBuffer.allocateDirect(count * 2).order(ByteOrder.nativeOrder()).asShortBuffer()

        private fun compileShader(type: Int, src: String): Int {
            val shader = GLES30.glCreateShader(type)
            GLES30.glShaderSource(shader, src)
            GLES30.glCompileShader(shader)
            return shader
        }

        private fun buildProgram(vsSrc: String, fsSrc: String): Int {
            val vs = compileShader(GLES30.GL_VERTEX_SHADER, vsSrc)
            val fs = compileShader(GLES30.GL_FRAGMENT_SHADER, fsSrc)
            val prog = GLES30.glCreateProgram()
            GLES30.glAttachShader(prog, vs)
            GLES30.glAttachShader(prog, fs)
            GLES30.glBindAttribLocation(prog, 0, "aPos")
            GLES30.glBindAttribLocation(prog, 1, "aUv")
            GLES30.glLinkProgram(prog)
            GLES30.glDeleteShader(vs)
            GLES30.glDeleteShader(fs)
            return prog
        }

        private const val VERTEX_SHADER = """#version 300 es
            layout(location = 0) in vec2 aPos;
            layout(location = 1) in vec2 aUv;
            uniform vec2 uScale;
            uniform vec2 uOffset;
            out vec2 vUv;
            void main() {
                gl_Position = vec4(aPos.x * uScale.x + uOffset.x, aPos.y * uScale.y + uOffset.y, 0.0, 1.0);
                // ayatsuri/moc3 UVs and Bitmap pixel buffers are both top-down (v=0 at top).
                vUv = aUv;
            }
        """

        private const val FRAGMENT_SHADER = """#version 300 es
            precision mediump float;
            in vec2 vUv;
            uniform sampler2D uTexture;
            uniform sampler2D uMaskTex;
            uniform vec2 uViewportSize;
            uniform float uOpacity;
            uniform int uBlendMode;
            uniform int uUseMask;
            uniform int uInvertMask;
            uniform int uMaskPass;
            out vec4 fragColor;
            void main() {
                vec4 tex = texture(uTexture, vUv);
                if (uMaskPass == 1) {
                    fragColor = vec4(0.0, 0.0, 0.0, tex.a);
                    return;
                }
                float maskVal = 1.0;
                if (uUseMask == 1) {
                    float m = texture(uMaskTex, gl_FragCoord.xy / uViewportSize).a;
                    maskVal = (uInvertMask == 1) ? (1.0 - m) : m;
                }
                float outAlpha = tex.a * uOpacity * maskVal;
                if (uBlendMode == 2) {
                    // Multiply blend preserves backdrop where alpha is 0
                    vec3 mulRgb = mix(vec3(1.0), tex.rgb, outAlpha);
                    fragColor = vec4(mulRgb, outAlpha);
                } else {
                    fragColor = vec4(tex.rgb * outAlpha, outAlpha);
                }
            }
        """
    }
}
