package com.ecosystemku.costumestudio.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.ecosystemku.costumestudio.model.ExportReport

@Composable
fun ExportSheet(
    projectName: String,
    initialAtlasSize: Int,
    exportReport: ExportReport?,
    onExport: (uri: Uri, atlasSize: Int) -> Unit,
    onDismiss: () -> Unit
) {
    var fileBaseName by remember(projectName) {
        mutableStateOf(
            projectName.lowercase()
                .replace(Regex("[^a-z0-9]+"), "_")
                .trim('_')
                .ifBlank { "rem_costume" }
        )
    }
    var atlasSize by remember(initialAtlasSize) {
        mutableIntStateOf(if (initialAtlasSize == 1024) 1024 else 2048)
    }

    val createZipLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/zip")
    ) { uri ->
        if (uri != null) {
            onExport(uri, atlasSize)
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Ekspor Paket Kostum (.zip)") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (exportReport != null) {
                    Text(
                        "Ekspor selesai!",
                        style = MaterialTheme.typography.titleSmall,
                        color = MaterialTheme.colorScheme.primary
                    )
                    Text(
                        "• Character.moc3 (Cubism 4.2): ${exportReport.moc3Bytes / 1024} KB\n" +
                            "• Tekstur: ${exportReport.texturePages.joinToString(", ")}\n" +
                            "• Motion tersalin: ${exportReport.copiedMotions} file\n" +
                            "• Item kustom: ${exportReport.customMeshCount}",
                        style = MaterialTheme.typography.bodySmall
                    )
                    if (exportReport.warnings.isNotEmpty()) {
                        Text(
                            "Catatan: ${exportReport.warnings.joinToString("; ")}",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.tertiary
                        )
                    }
                } else {
                    OutlinedTextField(
                        value = fileBaseName,
                        onValueChange = { fileBaseName = it },
                        label = { Text("Nama file kostum") },
                        suffix = { Text(".zip") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                    Spacer(Modifier.height(2.dp))
                    Text("Resolusi Atlas Tekstur Baru", style = MaterialTheme.typography.labelMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf(1024, 2048).forEach { size ->
                            FilterChip(
                                selected = atlasSize == size,
                                onClick = { atlasSize = size },
                                label = { Text("${size}×${size}") }
                            )
                        }
                    }
                    Text(
                        "Target ekspor: Cubism 4.2 (.moc3 V4_02) siap diimpor ke Rem-assistant.",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        },
        confirmButton = {
            if (exportReport != null) {
                Button(onClick = onDismiss) { Text("Selesai") }
            } else {
                Button(
                    onClick = {
                        val safeName = fileBaseName.trim().ifBlank { "rem_costume" }
                        createZipLauncher.launch("${safeName}_costume.zip")
                    }
                ) {
                    Text("Simpan ZIP")
                }
            }
        },
        dismissButton = {
            if (exportReport == null) {
                TextButton(onClick = onDismiss) { Text("Batal") }
            }
        }
    )
}
