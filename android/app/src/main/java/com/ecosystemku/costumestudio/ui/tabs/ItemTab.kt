package com.ecosystemku.costumestudio.ui.tabs

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Flip
import androidx.compose.material.icons.filled.Layers
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material.icons.filled.RotateLeft
import androidx.compose.material.icons.filled.RotateRight
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material.icons.filled.ZoomIn
import androidx.compose.material.icons.filled.ZoomOut
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ecosystemku.costumestudio.model.AttachTarget
import com.ecosystemku.costumestudio.model.CostumeItem
import com.ecosystemku.costumestudio.model.CostumeProject
import com.ecosystemku.costumestudio.model.DeformerInfo
import com.ecosystemku.costumestudio.model.DrawAnchorSide
import com.ecosystemku.costumestudio.model.DrawOrderAnchor
import com.ecosystemku.costumestudio.model.MeshPreset
import com.ecosystemku.costumestudio.model.ModelSummary

private data class LayerPreset(
    val id: String,
    val label: String,
    val anchor: DrawOrderAnchor
)

private fun buildLayerPresets(partIds: List<String>): List<LayerPreset> {
    val backHair = partIds.firstOrNull { it.equals("PartBackHair", ignoreCase = true) }
    val headPart = partIds.firstOrNull { it.equals("PartHead", ignoreCase = true) }
    val frontHair = partIds.firstOrNull { it.equals("PartFrontHair", ignoreCase = true) }
    val upperBody = partIds.firstOrNull { it.equals("PartUpperBody", ignoreCase = true) }

    return listOf(
        LayerPreset(
            id = "behind_all",
            label = "Blkg Kepala",
            anchor = if (backHair != null) {
                DrawOrderAnchor(DrawAnchorSide.BEFORE, backHair, 100f)
            } else {
                DrawOrderAnchor(DrawAnchorSide.EXACT, null, 100f)
            }
        ),
        LayerPreset(
            id = "behind_face",
            label = "Blkg Wajah",
            anchor = if (headPart != null) {
                DrawOrderAnchor(DrawAnchorSide.BEFORE, headPart, 350f)
            } else {
                DrawOrderAnchor(DrawAnchorSide.EXACT, null, 350f)
            }
        ),
        LayerPreset(
            id = "behind_hair",
            label = "Blkg Poni",
            anchor = if (frontHair != null) {
                DrawOrderAnchor(DrawAnchorSide.BEFORE, frontHair, 700f)
            } else {
                DrawOrderAnchor(DrawAnchorSide.EXACT, null, 700f)
            }
        ),
        LayerPreset(
            id = "front_body",
            label = "Dpn Badan",
            anchor = if (upperBody != null) {
                DrawOrderAnchor(DrawAnchorSide.AFTER, upperBody, 435f)
            } else {
                DrawOrderAnchor(DrawAnchorSide.EXACT, null, 435f)
            }
        ),
        LayerPreset(
            id = "front_all",
            label = "Paling Dpn",
            anchor = DrawOrderAnchor(DrawAnchorSide.EXACT, null, 950f)
        )
    )
}

@Composable
fun ItemTab(
    project: CostumeProject,
    summary: ModelSummary?,
    selectedItemId: String?,
    onSelectItem: (String?) -> Unit,
    onImportPng: (Uri) -> Unit,
    onImportPsd: (Uri) -> Unit,
    onUpdateItem: (String, (CostumeItem) -> CostumeItem) -> Unit,
    onMoveOrder: (String, Int) -> Unit,
    onRemoveItem: (String) -> Unit,
    onResetTransform: () -> Unit
) {
    val pngPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) onImportPng(uri)
    }
    val psdPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) onImportPsd(uri)
    }

    var anchorDialogItemId by remember { mutableStateOf<String?>(null) }
    var deformerDialogItemId by remember { mutableStateOf<String?>(null) }
    val partIds = remember(summary) { summary?.parts?.map { it.id }.orEmpty() }
    val deformers = remember(summary) { summary?.deformers.orEmpty() }
    val presets = remember(partIds) { buildLayerPresets(partIds) }

    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 8.dp)
        ) {
            Button(
                onClick = { pngPicker.launch(arrayOf("image/png", "image/*")) },
                modifier = Modifier.weight(1f)
            ) {
                Icon(Icons.Default.AddPhotoAlternate, contentDescription = null)
                Spacer(Modifier.width(6.dp))
                Text("+ Tambah PNG")
            }
            OutlinedButton(
                onClick = { psdPicker.launch(arrayOf("image/vnd.adobe.photoshop", "application/octet-stream", "*/*")) },
                modifier = Modifier.weight(1f)
            ) {
                Icon(Icons.Default.Layers, contentDescription = null)
                Spacer(Modifier.width(6.dp))
                Text("+ Impor PSD")
            }
        }

        if (project.customItems.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(16.dp),
                verticalArrangement = Arrangement.Center,
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    "Belum ada item kostum atau aksesoris.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
                Text(
                    "Tambahkan PNG transparan atau file .psd berlapis.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        } else {
            LazyColumn(
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                items(project.customItems, key = { it.id }) { item ->
                    val isSelected = item.id == selectedItemId
                    ItemRowCard(
                        item = item,
                        isSelected = isSelected,
                        presets = presets,
                        hasParts = partIds.isNotEmpty(),
                        hasDeformers = deformers.isNotEmpty(),
                        onSelect = { onSelectItem(if (isSelected) null else item.id) },
                        onToggleVisible = { onUpdateItem(item.id) { it.copy(visible = !it.visible) } },
                        onMoveUp = { onMoveOrder(item.id, -1) },
                        onMoveDown = { onMoveOrder(item.id, 1) },
                        onSetAttach = { target ->
                            onUpdateItem(item.id) {
                                it.copy(attachTarget = target, targetDeformerId = null)
                            }
                        },
                        onOpenDeformerPicker = { deformerDialogItemId = item.id },
                        onSetMesh = { preset -> onUpdateItem(item.id) { it.copy(meshPreset = preset) } },
                        onSetAnchor = { anchor ->
                            onUpdateItem(item.id) { it.copy(drawOrderAnchor = anchor) }
                        },
                        onOpenCustomAnchorPicker = { anchorDialogItemId = item.id },
                        onScaleStep = { factor ->
                            onUpdateItem(item.id) { cur ->
                                val t = cur.transform
                                cur.copy(
                                    transform = t.copy(
                                        scaleX = (t.scaleX * factor).coerceIn(0.1f, 8f),
                                        scaleY = (t.scaleY * factor).coerceIn(0.1f, 8f)
                                    )
                                )
                            }
                        },
                        onRotateStep = { deltaDeg ->
                            onUpdateItem(item.id) { cur ->
                                val t = cur.transform
                                cur.copy(
                                    transform = t.copy(
                                        rotationDeg = (t.rotationDeg + deltaDeg) % 360f
                                    )
                                )
                            }
                        },
                        onMirror = { onUpdateItem(item.id) { it.copy(mirrorX = !it.mirrorX) } },
                        onResetTransform = onResetTransform,
                        onDelete = { onRemoveItem(item.id) }
                    )
                }
            }
        }
    }

    val targetItem = project.customItems.find { it.id == anchorDialogItemId }
    if (targetItem != null && partIds.isNotEmpty()) {
        DrawOrderPartPickerDialog(
            current = targetItem.drawOrderAnchor,
            partIds = partIds,
            onSelect = { anchor ->
                onUpdateItem(targetItem.id) { it.copy(drawOrderAnchor = anchor) }
                anchorDialogItemId = null
            },
            onDismiss = { anchorDialogItemId = null }
        )
    }

    val deformerTargetItem = project.customItems.find { it.id == deformerDialogItemId }
    if (deformerTargetItem != null && deformers.isNotEmpty()) {
        DeformerPickerDialog(
            currentDeformerId = deformerTargetItem.targetDeformerId,
            deformers = deformers,
            onSelect = { deformerId ->
                onUpdateItem(deformerTargetItem.id) {
                    it.copy(attachTarget = AttachTarget.CUSTOM, targetDeformerId = deformerId)
                }
                deformerDialogItemId = null
            },
            onDismiss = { deformerDialogItemId = null }
        )
    }
}

@Composable
private fun DeformerPickerDialog(
    currentDeformerId: String?,
    deformers: List<DeformerInfo>,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit
) {
    var category by remember { mutableStateOf("Semua") }
    var query by remember { mutableStateOf("") }

    val filtered = remember(deformers, category, query) {
        val q = query.trim()
        deformers.filter { d ->
            val hay = (d.id + " " + d.boundParams.joinToString(" ")).lowercase()
            val matchesCat = when (category) {
                "Lengan" -> listOf("arm", "shoulder", "elbow", "wrist", "hand", "sleeve").any { it in hay }
                "Badan" -> listOf("body", "chest", "torso", "waist", "skirt", "breath", "neck").any { it in hay }
                "Kepala" -> listOf("head", "face", "hair", "angle", "ear", "eye", "mouth").any { it in hay }
                else -> true
            }
            val matchesQuery = q.isEmpty() || hay.contains(q.lowercase())
            matchesCat && matchesQuery
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Pilih Sendi / Deformer") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                ) {
                    listOf("Semua", "Lengan", "Badan", "Kepala").forEach { cat ->
                        FilterChip(
                            selected = category == cat,
                            onClick = { category = cat },
                            label = { Text(cat, style = MaterialTheme.typography.labelSmall) }
                        )
                    }
                }
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    singleLine = true,
                    leadingIcon = { Icon(Icons.Default.Search, contentDescription = null) },
                    placeholder = { Text("Cari ID sendi / parameter...") },
                    modifier = Modifier.fillMaxWidth()
                )
                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 260.dp)
                ) {
                    items(filtered, key = { it.index }) { def ->
                        val isCurrent = currentDeformerId == def.id
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSelect(def.id) }
                                .padding(horizontal = 8.dp, vertical = 8.dp)
                        ) {
                            Text(
                                "${def.id} (${def.kind})",
                                style = MaterialTheme.typography.bodyMedium,
                                fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
                                color = if (isCurrent) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            if (def.boundParams.isNotEmpty()) {
                                Text(
                                    def.boundParams.joinToString(", "),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Tutup") }
        }
    )
}

@Composable
private fun DrawOrderPartPickerDialog(
    current: DrawOrderAnchor,
    partIds: List<String>,
    onSelect: (DrawOrderAnchor) -> Unit,
    onDismiss: () -> Unit
) {
    var side by remember(current) {
        mutableStateOf(
            if (current.side == DrawAnchorSide.BEFORE) DrawAnchorSide.BEFORE else DrawAnchorSide.AFTER
        )
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Pilih Posisi Layer Part") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = side == DrawAnchorSide.BEFORE,
                        onClick = { side = DrawAnchorSide.BEFORE },
                        label = { Text("Di Belakang Part") }
                    )
                    FilterChip(
                        selected = side == DrawAnchorSide.AFTER,
                        onClick = { side = DrawAnchorSide.AFTER },
                        label = { Text("Di Depan Part") }
                    )
                }
                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 280.dp)
                ) {
                    items(partIds) { pid ->
                        val isCurrent = current.partId == pid && current.side == side
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSelect(DrawOrderAnchor(side = side, partId = pid)) }
                                .padding(horizontal = 8.dp, vertical = 10.dp)
                        ) {
                            Text(
                                pid,
                                style = MaterialTheme.typography.bodyMedium,
                                fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Normal,
                                color = if (isCurrent) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Tutup") }
        }
    )
}

@Composable
private fun ItemRowCard(
    item: CostumeItem,
    isSelected: Boolean,
    presets: List<LayerPreset>,
    hasParts: Boolean,
    hasDeformers: Boolean,
    onSelect: () -> Unit,
    onToggleVisible: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onSetAttach: (AttachTarget) -> Unit,
    onOpenDeformerPicker: () -> Unit,
    onSetMesh: (MeshPreset) -> Unit,
    onSetAnchor: (DrawOrderAnchor) -> Unit,
    onOpenCustomAnchorPicker: () -> Unit,
    onScaleStep: (Float) -> Unit,
    onRotateStep: (Float) -> Unit,
    onMirror: () -> Unit,
    onResetTransform: () -> Unit,
    onDelete: () -> Unit
) {
    val matchedPreset = presets.firstOrNull {
        it.anchor.side == item.drawOrderAnchor.side &&
            it.anchor.partId == item.drawOrderAnchor.partId &&
            (it.anchor.side != DrawAnchorSide.EXACT || it.anchor.value == item.drawOrderAnchor.value)
    }

    Card(
        onClick = onSelect,
        border = if (isSelected) BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary) else null,
        colors = CardDefaults.cardColors(
            containerColor = if (isSelected) {
                MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.25f)
            } else {
                MaterialTheme.colorScheme.surfaceContainerLow
            }
        ),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(10.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth()
            ) {
                IconButton(onClick = onToggleVisible) {
                    Icon(
                        if (item.visible) Icons.Default.Visibility else Icons.Default.VisibilityOff,
                        contentDescription = "Toggle Tampil"
                    )
                }
                Text(
                    item.name,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                IconButton(onClick = onMoveUp) {
                    Icon(Icons.Default.ArrowUpward, contentDescription = "Naik Layer")
                }
                IconButton(onClick = onMoveDown) {
                    Icon(Icons.Default.ArrowDownward, contentDescription = "Turun Layer")
                }
                IconButton(onClick = onMirror) {
                    Icon(Icons.Default.Flip, contentDescription = "Mirror Horizontal")
                }
                if (isSelected) {
                    IconButton(onClick = onResetTransform) {
                        Icon(Icons.Default.RestartAlt, contentDescription = "Reset Transform")
                    }
                }
                IconButton(onClick = onDelete) {
                    Icon(Icons.Default.Delete, contentDescription = "Hapus Item")
                }
            }

            // Induk Gerak Pills
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
            ) {
                listOf(
                    AttachTarget.BODY to "Badan",
                    AttachTarget.HEAD to "Kepala",
                    AttachTarget.NECK to "Leher",
                    AttachTarget.ARM_R to "Lgn Kiri Layar",
                    AttachTarget.ARM_L to "Lgn Kanan Layar",
                    AttachTarget.ROOT to "Statis"
                ).forEach { (target, label) ->
                    FilterChip(
                        selected = item.attachTarget == target,
                        onClick = { onSetAttach(target) },
                        label = { Text(label, style = MaterialTheme.typography.labelSmall) }
                    )
                }
                if (hasDeformers) {
                    val customDefLabel = if (item.attachTarget == AttachTarget.CUSTOM && !item.targetDeformerId.isNullOrBlank()) {
                        "Sendi: ${item.targetDeformerId}"
                    } else {
                        "Pilih Sendi..."
                    }
                    FilterChip(
                        selected = item.attachTarget == AttachTarget.CUSTOM,
                        onClick = onOpenDeformerPicker,
                        label = {
                            Text(
                                customDefLabel,
                                style = MaterialTheme.typography.labelSmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    )
                }
            }

            // Posisi Depan / Belakang Presets
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
            ) {
                presets.forEach { p ->
                    FilterChip(
                        selected = matchedPreset?.id == p.id,
                        onClick = { onSetAnchor(p.anchor) },
                        label = { Text(p.label, style = MaterialTheme.typography.labelSmall) }
                    )
                }
                if (hasParts) {
                    val customTxt = if (matchedPreset == null) {
                        val sideTxt = if (item.drawOrderAnchor.side == DrawAnchorSide.BEFORE) "Blkg" else "Dpn"
                        "$sideTxt ${item.drawOrderAnchor.partId ?: "Part"}"
                    } else {
                        "Pilih Part..."
                    }
                    FilterChip(
                        selected = matchedPreset == null,
                        onClick = onOpenCustomAnchorPicker,
                        label = { Text(customTxt, style = MaterialTheme.typography.labelSmall) }
                    )
                }
            }

            // Kepadatan Mesh + Kontrol Ukuran/Putar Halus
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
            ) {
                listOf(
                    MeshPreset.LIGHT to "Ringan",
                    MeshPreset.STANDARD to "Standar",
                    MeshPreset.DENSE to "Halus"
                ).forEach { (preset, label) ->
                    FilterChip(
                        selected = item.meshPreset == preset,
                        onClick = { onSetMesh(preset) },
                        label = { Text(label, style = MaterialTheme.typography.labelSmall) }
                    )
                }
                if (isSelected) {
                    IconButton(onClick = { onScaleStep(0.9f) }) {
                        Icon(Icons.Default.ZoomOut, contentDescription = "Perkecil")
                    }
                    IconButton(onClick = { onScaleStep(1.1f) }) {
                        Icon(Icons.Default.ZoomIn, contentDescription = "Perbesar")
                    }
                    IconButton(onClick = { onRotateStep(-10f) }) {
                        Icon(Icons.Default.RotateLeft, contentDescription = "Putar Kiri")
                    }
                    IconButton(onClick = { onRotateStep(10f) }) {
                        Icon(Icons.Default.RotateRight, contentDescription = "Putar Kanan")
                    }
                }
            }
        }
    }
}
