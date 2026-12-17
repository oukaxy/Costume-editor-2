package com.ecosystemku.costumestudio.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.ecosystemku.costumestudio.model.PsdLayerInfo

@Composable
fun PsdLayerPickerDialog(
    layers: List<PsdLayerInfo>,
    onConfirm: (List<Int>) -> Unit,
    onDismiss: () -> Unit
) {
    val checked = remember(layers) {
        mutableStateMapOf<Int, Boolean>().apply {
            layers.forEach { put(it.index, it.visible) }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Pilih Layer PSD (${layers.size})") },
        text = {
            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 360.dp)
            ) {
                items(layers, key = { it.index }) { layer ->
                    val isChecked = checked[layer.index] == true
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Checkbox(
                            checked = isChecked,
                            onCheckedChange = { checked[layer.index] = it }
                        )
                        Spacer(Modifier.width(6.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(layer.name, style = MaterialTheme.typography.bodyMedium)
                            val groupPath = if (layer.groups.isEmpty()) "" else "${layer.groups.joinToString("/")} • "
                            Text(
                                "$groupPath${layer.width}×${layer.height}",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val selected = layers.filter { checked[it.index] == true }.map { it.index }
                    onConfirm(selected)
                }
            ) {
                Text("Impor Terpilih")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Batal")
            }
        }
    )
}
