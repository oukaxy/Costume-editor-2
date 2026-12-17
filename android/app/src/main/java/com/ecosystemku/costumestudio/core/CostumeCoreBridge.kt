package com.ecosystemku.costumestudio.core

import com.ecosystemku.costumestudio.model.CostumeProject
import com.ecosystemku.costumestudio.model.ExportReport
import com.ecosystemku.costumestudio.model.ExtractedLayerPng
import com.ecosystemku.costumestudio.model.ImageSize
import com.ecosystemku.costumestudio.model.ModelSummary
import com.ecosystemku.costumestudio.model.NativeEnvelope
import com.ecosystemku.costumestudio.model.PsdLayerInfo
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.nio.ByteBuffer
import java.nio.ByteOrder

data class FrameDrawable(
    val meshIndex: Int,
    val textureIndex: Int,
    val flags: Int,
    val opacity: Float,
    val vertexCount: Int,
    val indexCount: Int,
    val maskIndices: IntArray,
    val positionsXy: FloatArray,
    val uvs: FloatArray,
    val indices: ShortArray
)

data class FramePacket(
    val canvasWidth: Float,
    val canvasHeight: Float,
    val pixelsPerUnit: Float,
    val drawables: List<FrameDrawable>,
    val maskGeometries: Map<Int, FrameDrawable>
)

object FramePacketDecoder {
    fun parse(bytes: ByteArray): FramePacket? {
        if (bytes.size < 20) return null
        val buf = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        val canvasWidth = buf.float
        val canvasHeight = buf.float
        val pixelsPerUnit = buf.float
        val drawablesCount = buf.int
        val masksCount = buf.int

        fun readDrawable(): FrameDrawable {
            val meshIndex = buf.int
            val textureIndex = buf.int
            val flags = buf.int
            val opacity = buf.float
            val vertexCount = buf.int
            val indexCount = buf.int
            val maskCount = buf.int
            val masks = IntArray(maskCount) { buf.int }
            val pos = FloatArray(vertexCount * 2) { buf.float }
            val uvs = FloatArray(vertexCount * 2) { buf.float }
            val indices = ShortArray(indexCount) { buf.short }
            return FrameDrawable(
                meshIndex = meshIndex,
                textureIndex = textureIndex,
                flags = flags,
                opacity = opacity,
                vertexCount = vertexCount,
                indexCount = indexCount,
                maskIndices = masks,
                positionsXy = pos,
                uvs = uvs,
                indices = indices
            )
        }

        val drawables = ArrayList<FrameDrawable>(drawablesCount)
        repeat(drawablesCount) { drawables.add(readDrawable()) }
        val maskMap = HashMap<Int, FrameDrawable>(masksCount)
        repeat(masksCount) {
            val d = readDrawable()
            maskMap[d.meshIndex] = d
        }
        return FramePacket(
            canvasWidth = canvasWidth,
            canvasHeight = canvasHeight,
            pixelsPerUnit = pixelsPerUnit,
            drawables = drawables,
            maskGeometries = maskMap
        )
    }
}

object CostumeCoreBridge {
    @Volatile
    private var loaded = false

    private fun ensureLoaded() {
        if (!loaded) {
            synchronized(this) {
                if (!loaded) {
                    System.loadLibrary("costume_core")
                    loaded = true
                }
            }
        }
    }

    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    private external fun nativeInspectModel(moc3Path: String): String
    private external fun nativeCreateSession(modelDir: String): Long
    private external fun nativeDestroySession(handle: Long)
    private external fun nativeGetSessionSummary(handle: Long): String
    private external fun nativeUpdateProjectOnSession(handle: Long, projectJson: String): String
    private external fun nativeGetBaseTexturePaths(handle: Long): Array<String>?
    private external fun nativeGetCustomAtlasPages(handle: Long): Array<ByteArray>?
    private external fun nativeEvaluateFrame(handle: Long, paramsJson: String, dtSeconds: Float): ByteArray?
    private external fun nativeNormalizePng(srcPath: String, dstPath: String, maxSide: Int): String
    private external fun nativeListPsdLayers(psdPath: String): String
    private external fun nativeExtractPsdLayers(
        psdPath: String,
        indices: IntArray,
        outDir: String,
        maxSide: Int,
        canvasWidth: Float,
        canvasHeight: Float
    ): String
    private external fun nativeExportZip(baseDir: String, projectJson: String, outZipPath: String): String

    private fun <T> decodeEnvelope(raw: String, serializer: KSerializer<T>): Result<T> {
        return runCatching {
            val env = json.decodeFromString(NativeEnvelope.serializer(serializer), raw)
            if (env.ok && env.data != null) {
                env.data
            } else {
                error(env.error ?: "Unknown native error")
            }
        }
    }

    fun inspectModel(moc3Path: String): Result<ModelSummary> {
        ensureLoaded()
        return decodeEnvelope(nativeInspectModel(moc3Path), ModelSummary.serializer())
    }

    fun createSession(modelDir: String): Long {
        ensureLoaded()
        return nativeCreateSession(modelDir)
    }

    fun destroySession(handle: Long) {
        if (handle != 0L) {
            ensureLoaded()
            nativeDestroySession(handle)
        }
    }

    fun getSessionSummary(handle: Long): Result<ModelSummary> {
        ensureLoaded()
        return decodeEnvelope(nativeGetSessionSummary(handle), ModelSummary.serializer())
    }

    fun updateProjectOnSession(handle: Long, project: CostumeProject): Result<Int> {
        ensureLoaded()
        val rawProj = json.encodeToString(CostumeProject.serializer(), project)
        return decodeEnvelope(
            nativeUpdateProjectOnSession(handle, rawProj),
            kotlinx.serialization.serializer<Int>()
        )
    }

    fun getBaseTexturePaths(handle: Long): List<String> {
        ensureLoaded()
        return nativeGetBaseTexturePaths(handle)?.toList().orEmpty()
    }

    fun getCustomAtlasPages(handle: Long): List<ByteArray> {
        ensureLoaded()
        return nativeGetCustomAtlasPages(handle)?.toList().orEmpty()
    }

    fun normalizePng(srcPath: String, dstPath: String, maxSide: Int = 2048): Result<ImageSize> {
        ensureLoaded()
        return decodeEnvelope(nativeNormalizePng(srcPath, dstPath, maxSide), ImageSize.serializer())
    }

    fun listPsdLayers(psdPath: String): Result<List<PsdLayerInfo>> {
        ensureLoaded()
        return decodeEnvelope(nativeListPsdLayers(psdPath), ListSerializer(PsdLayerInfo.serializer()))
    }

    fun extractPsdLayers(
        psdPath: String,
        indices: IntArray,
        outDir: String,
        maxSide: Int,
        canvasWidth: Float,
        canvasHeight: Float
    ): Result<List<ExtractedLayerPng>> {
        ensureLoaded()
        return decodeEnvelope(
            nativeExtractPsdLayers(psdPath, indices, outDir, maxSide, canvasWidth, canvasHeight),
            ListSerializer(ExtractedLayerPng.serializer())
        )
    }

    fun exportZip(baseDir: String, project: CostumeProject, outZipPath: String): Result<ExportReport> {
        ensureLoaded()
        val rawProj = json.encodeToString(CostumeProject.serializer(), project)
        return decodeEnvelope(nativeExportZip(baseDir, rawProj, outZipPath), ExportReport.serializer())
    }

    fun evaluateFrame(
        handle: Long,
        paramOverrides: Map<String, Float>,
        dtSeconds: Float
    ): FramePacket? {
        if (handle == 0L) return null
        ensureLoaded()
        val paramsJson = json.encodeToString(
            kotlinx.serialization.builtins.MapSerializer(
                kotlinx.serialization.serializer<String>(),
                kotlinx.serialization.serializer<Float>()
            ),
            paramOverrides
        )
        val bytes = nativeEvaluateFrame(handle, paramsJson, dtSeconds) ?: return null
        return FramePacketDecoder.parse(bytes)
    }
}
