package com.ecosystemku.costumestudio.model

import kotlinx.serialization.Serializable

@Serializable
enum class AttachTarget {
    HEAD,
    BODY,
    NECK,
    ARM_L,
    ARM_R,
    ROOT,
    CUSTOM
}

@Serializable
enum class MeshPreset {
    LIGHT,
    STANDARD,
    DENSE
}

@Serializable
enum class ItemBlendMode {
    NORMAL,
    ADD,
    MULTIPLY
}

@Serializable
enum class DrawAnchorSide {
    BEFORE,
    AFTER,
    EXACT
}

@Serializable
data class DrawOrderAnchor(
    val side: DrawAnchorSide = DrawAnchorSide.AFTER,
    val partId: String? = "PartUpperBody",
    val value: Float = 520f
)

@Serializable
data class ItemTransform(
    val centerX: Float = 0f,
    val centerY: Float = 0f,
    val scaleX: Float = 1f,
    val scaleY: Float = 1f,
    val rotationDeg: Float = 0f
)

@Serializable
data class CostumeItem(
    val id: String,
    val name: String,
    val sourcePngPath: String,
    val visible: Boolean = true,
    val transform: ItemTransform = ItemTransform(),
    val attachTarget: AttachTarget = AttachTarget.BODY,
    val targetDeformerId: String? = null,
    val meshPreset: MeshPreset = MeshPreset.STANDARD,
    val drawOrderAnchor: DrawOrderAnchor = DrawOrderAnchor(),
    val opacity: Float = 1f,
    val blendMode: ItemBlendMode = ItemBlendMode.NORMAL,
    val mirrorX: Boolean = false
)

@Serializable
data class CostumeProject(
    val id: String,
    val name: String,
    val baseModelDir: String,
    val hiddenPartIds: List<String> = emptyList(),
    val hiddenMeshIds: List<String> = emptyList(),
    val customItems: List<CostumeItem> = emptyList(),
    val maxAtlasSize: Int = 2048,
    val updatedAtEpochMs: Long = 0L
)

@Serializable
data class CanvasSummary(
    val width: Float,
    val height: Float,
    val originX: Float,
    val originY: Float,
    val pixelsPerUnit: Float
)

@Serializable
data class PartInfo(
    val index: Int,
    val id: String,
    val parentPart: Int? = null,
    val visible: Boolean,
    val meshCount: Int,
    val minDrawOrder: Float,
    val maxDrawOrder: Float,
    val centerX: Float = 0f,
    val centerY: Float = 0f
)

@Serializable
data class DeformerInfo(
    val index: Int,
    val id: String,
    val kind: String,
    val parentDeformer: Int? = null,
    val boundParams: List<String> = emptyList()
)

@Serializable
data class ParamInfo(
    val index: Int,
    val id: String,
    val min: Float,
    val max: Float,
    val default: Float
)

@Serializable
data class ArtMeshInfo(
    val index: Int,
    val id: String,
    val parentPart: Int? = null,
    val drawOrder: Float = 500f,
    val visible: Boolean = true
)

@Serializable
data class ModelSummary(
    val canvas: CanvasSummary,
    val parts: List<PartInfo>,
    val meshes: List<ArtMeshInfo> = emptyList(),
    val deformers: List<DeformerInfo>,
    val parameters: List<ParamInfo>,
    val resolvedAnchors: Map<String, Int?> = emptyMap()
)

@Serializable
data class PsdLayerInfo(
    val index: Int,
    val name: String,
    val groups: List<String> = emptyList(),
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
    val docWidth: Int,
    val docHeight: Int,
    val visible: Boolean,
    val opacity: Float
)

@Serializable
data class ExtractedLayerPng(
    val index: Int,
    val name: String,
    val pngPath: String,
    val width: Int,
    val height: Int,
    val suggestedCenterX: Float,
    val suggestedCenterY: Float
)

@Serializable
data class ImageSize(
    val width: Int,
    val height: Int
)

@Serializable
data class ExportReport(
    val moc3Bytes: Int,
    val texturePages: List<String>,
    val copiedMotions: Int,
    val customMeshCount: Int,
    val warnings: List<String> = emptyList()
)

@Serializable
data class NativeEnvelope<T>(
    val ok: Boolean,
    val data: T? = null,
    val error: String? = null
)
