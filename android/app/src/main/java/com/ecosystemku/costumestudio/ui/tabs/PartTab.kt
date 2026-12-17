package com.ecosystemku.costumestudio.ui.tabs

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Checkroom
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.ecosystemku.costumestudio.model.ArtMeshInfo
import com.ecosystemku.costumestudio.model.PartInfo

@Composable
fun PartTab(
    parts: List<PartInfo>,
    meshes: List<ArtMeshInfo>,
    hiddenPartIds: List<String>,
    hiddenMeshIds: List<String>,
    onTogglePart: (String) -> Unit,
    onToggleMesh: (String) -> Unit,
    onQuickHideClothes: () -> Unit
) {
    val expandedParts = remember { mutableStateMapOf<Int, Boolean>() }
    val meshesByPart = remember(meshes) {
        meshes.groupBy { it.parentPart }
            .mapValues { (_, list) -> list.sortedByDescending { it.drawOrder } }
    }
    val hiddenMeshSet = remember(hiddenMeshIds) { hiddenMeshIds.toSet() }

    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            FilledTonalButton(
                onClick = onQuickHideClothes,
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.Checkroom, contentDescription = null)
                Spacer(Modifier.width(8.dp))
                Text("Sembunyikan / Tampilkan Baju Lama")
            }
        }

        LazyColumn(
            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier.fillMaxSize()
        ) {
            items(parts, key = { it.index }) { part ->
                val isHidden = part.id in hiddenPartIds
                val childMeshes = meshesByPart[part.index].orEmpty()
                val isExpanded = expandedParts[part.index] == true
                val hiddenChildCount = childMeshes.count { it.id in hiddenMeshSet }

                Surface(
                    tonalElevation = 1.dp,
                    shape = MaterialTheme.shapes.small,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.fillMaxWidth()) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable(enabled = childMeshes.isNotEmpty()) {
                                    expandedParts[part.index] = !isExpanded
                                }
                                .padding(horizontal = 8.dp, vertical = 4.dp)
                        ) {
                            if (childMeshes.isNotEmpty()) {
                                IconButton(onClick = { expandedParts[part.index] = !isExpanded }) {
                                    Icon(
                                        if (isExpanded) Icons.Default.ExpandLess else Icons.Default.ExpandMore,
                                        contentDescription = if (isExpanded) "Tutup mesh" else "Lihat mesh"
                                    )
                                }
                            } else {
                                Spacer(Modifier.width(12.dp))
                            }
                            Column(modifier = Modifier.weight(1f)) {
                                Text(part.id, style = MaterialTheme.typography.bodyMedium)
                                val hiddenSuffix =
                                    if (hiddenChildCount > 0) " • $hiddenChildCount mesh off" else ""
                                Text(
                                    "${part.meshCount} mesh • order ${part.minDrawOrder.toInt()}..${part.maxDrawOrder.toInt()}$hiddenSuffix",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                            IconButton(onClick = { onTogglePart(part.id) }) {
                                Icon(
                                    if (isHidden) Icons.Default.VisibilityOff else Icons.Default.Visibility,
                                    contentDescription = if (isHidden) "Tampilkan" else "Sembunyikan",
                                    tint = if (isHidden) MaterialTheme.colorScheme.outline else MaterialTheme.colorScheme.primary
                                )
                            }
                        }

                        if (isExpanded && childMeshes.isNotEmpty()) {
                            Column(
                                verticalArrangement = Arrangement.spacedBy(2.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(start = 24.dp, end = 8.dp, bottom = 6.dp)
                            ) {
                                childMeshes.forEach { mesh ->
                                    val meshHidden = isHidden || (mesh.id in hiddenMeshSet)
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 6.dp, vertical = 2.dp)
                                    ) {
                                        Column(modifier = Modifier.weight(1f)) {
                                            Text(
                                                mesh.id,
                                                style = MaterialTheme.typography.bodySmall
                                            )
                                            Text(
                                                "order ${mesh.drawOrder.toInt()}",
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant
                                            )
                                        }
                                        IconButton(
                                            onClick = { onToggleMesh(mesh.id) },
                                            enabled = !isHidden
                                        ) {
                                            Icon(
                                                if (meshHidden) Icons.Default.VisibilityOff else Icons.Default.Visibility,
                                                contentDescription = if (meshHidden) "Tampilkan mesh" else "Sembunyikan mesh",
                                                tint = if (meshHidden) {
                                                    MaterialTheme.colorScheme.outline
                                                } else {
                                                    MaterialTheme.colorScheme.secondary
                                                }
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
