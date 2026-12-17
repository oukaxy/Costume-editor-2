package com.ecosystemku.costumestudio.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Redo
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.filled.CenterFocusStrong
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.OpenWith
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ecosystemku.costumestudio.gl.Live2DPreviewRenderer
import com.ecosystemku.costumestudio.gl.Live2DPreviewView
import com.ecosystemku.costumestudio.ui.tabs.ItemTab
import com.ecosystemku.costumestudio.ui.tabs.MotionTestTab
import com.ecosystemku.costumestudio.ui.tabs.PartTab

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EditorScreen(
    state: EditorUiState,
    renderer: Live2DPreviewRenderer,
    viewModel: EditorViewModel
) {
    val project = state.activeProject ?: return
    val summary = state.modelSummary
    var selectedTab by remember { mutableIntStateOf(0) }
    var showExportSheet by remember { mutableStateOf(false) }

    val selectedItem = project.customItems.find { it.id == state.selectedItemId }

    Scaffold(
        topBar = {
            TopAppBar(
                navigationIcon = {
                    IconButton(onClick = viewModel::closeEditor) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Kembali")
                    }
                },
                title = {
                    Text(
                        project.name,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.titleMedium
                    )
                },
                actions = {
                    IconButton(onClick = viewModel::undo, enabled = state.canUndo) {
                        Icon(Icons.AutoMirrored.Filled.Undo, contentDescription = "Undo")
                    }
                    IconButton(onClick = viewModel::redo, enabled = state.canRedo) {
                        Icon(Icons.AutoMirrored.Filled.Redo, contentDescription = "Redo")
                    }
                    IconButton(onClick = viewModel::togglePreviewPlay) {
                        Icon(
                            if (state.isPreviewPlaying) Icons.Default.Stop else Icons.Default.PlayArrow,
                            contentDescription = if (state.isPreviewPlaying) "Hentikan Preview" else "Putar Preview",
                            tint = if (state.isPreviewPlaying) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            }
                        )
                    }
                    IconButton(onClick = { showExportSheet = true }) {
                        Icon(Icons.Default.Download, contentDescription = "Export ZIP")
                    }
                }
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
        ) {
            // Viewport Kanvas (62% tinggi layar)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(0.62f)
            ) {
                Live2DPreviewView(
                    renderer = renderer,
                    camera = state.camera,
                    selectedItem = selectedItem,
                    showGizmo = state.showGizmo,
                    onCameraChange = viewModel::setCamera,
                    onTransformSelectedItem = viewModel::transformSelectedItem,
                    modifier = Modifier.fillMaxSize()
                )

                // Status badge if an item is selected for gesture transform
                if (selectedItem != null) {
                    Surface(
                        onClick = { viewModel.selectItem(null) },
                        color = Color.Black.copy(alpha = 0.65f),
                        shape = RoundedCornerShape(16.dp),
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .padding(10.dp)
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)
                        ) {
                            Text(
                                "Mode Geser: ${selectedItem.name} • Ketuk untuk Kamera",
                                color = Color.White,
                                style = MaterialTheme.typography.labelSmall
                            )
                            Spacer(Modifier.width(6.dp))
                            Icon(
                                Icons.Default.Close,
                                contentDescription = "Mode Kamera",
                                tint = Color.White
                            )
                        }
                    }
                }

                // Floating canvas controls
                Column(
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(10.dp)
                ) {
                    FilledTonalIconButton(onClick = viewModel::toggleGizmo) {
                        Icon(Icons.Default.OpenWith, contentDescription = "Toggle Gizmo")
                    }
                    FilledTonalIconButton(onClick = viewModel::resetCamera) {
                        Icon(Icons.Default.Refresh, contentDescription = "Reset Zoom Kamera")
                    }
                    if (selectedItem != null) {
                        FilledTonalIconButton(onClick = viewModel::snapSelectedToCenter) {
                            Icon(Icons.Default.CenterFocusStrong, contentDescription = "Snap ke Tengah")
                        }
                    }
                }
            }

            // Bottom Control Panel (38% tinggi layar)
            Surface(
                tonalElevation = 3.dp,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(0.38f)
            ) {
                Column(modifier = Modifier.fillMaxSize()) {
                    TabRow(selectedTabIndex = selectedTab) {
                        Tab(
                            selected = selectedTab == 0,
                            onClick = { selectedTab = 0 },
                            text = { Text("Item (${project.customItems.size})") }
                        )
                        Tab(
                            selected = selectedTab == 1,
                            onClick = { selectedTab = 1 },
                            text = { Text("Part Asli") }
                        )
                        Tab(
                            selected = selectedTab == 2,
                            onClick = { selectedTab = 2 },
                            text = { Text("Uji Gerak") }
                        )
                    }

                    when (selectedTab) {
                        0 -> ItemTab(
                            project = project,
                            summary = summary,
                            selectedItemId = state.selectedItemId,
                            onSelectItem = viewModel::selectItem,
                            onImportPng = viewModel::importPngItem,
                            onImportPsd = viewModel::openPsdPicker,
                            onUpdateItem = viewModel::updateItem,
                            onMoveOrder = viewModel::moveItemOrder,
                            onRemoveItem = viewModel::removeItem,
                            onResetTransform = viewModel::resetSelectedTransform
                        )
                        1 -> PartTab(
                            parts = summary?.parts.orEmpty(),
                            meshes = summary?.meshes.orEmpty(),
                            hiddenPartIds = project.hiddenPartIds,
                            hiddenMeshIds = project.hiddenMeshIds,
                            onTogglePart = viewModel::togglePartHidden,
                            onToggleMesh = viewModel::toggleMeshHidden,
                            onQuickHideClothes = viewModel::toggleQuickHideOldClothes
                        )
                        2 -> MotionTestTab(
                            parameters = summary?.parameters.orEmpty(),
                            paramValues = state.paramValues,
                            onParamChange = viewModel::setParamValue,
                            onResetPose = viewModel::resetPoseNeutral,
                            onValidateWebView = viewModel::runCubismWebValidator
                        )
                    }
                }
            }
        }
    }

    if (state.psdLayers.isNotEmpty()) {
        PsdLayerPickerDialog(
            layers = state.psdLayers,
            onConfirm = viewModel::confirmPsdLayers,
            onDismiss = viewModel::cancelPsdPicker
        )
    }

    if (showExportSheet) {
        ExportSheet(
            projectName = project.name,
            initialAtlasSize = project.maxAtlasSize,
            exportReport = state.exportReport,
            onExport = { uri, atlasSize -> viewModel.exportToSafUri(uri, atlasSize) },
            onDismiss = {
                viewModel.dismissExportReport()
                showExportSheet = false
            }
        )
    }

    if (state.validatorModelDir != null) {
        WebViewValidatorDialog(
            modelDirPath = state.validatorModelDir,
            onDismiss = viewModel::dismissValidator
        )
    }

    if (state.isBusy) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.55f)),
            contentAlignment = Alignment.Center
        ) {
            Surface(shape = RoundedCornerShape(16.dp), tonalElevation = 6.dp) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.padding(20.dp)
                ) {
                    CircularProgressIndicator()
                    Spacer(Modifier.width(16.dp))
                    Text(state.busyMessage ?: "Memproses...")
                }
            }
        }
    }

    if (state.errorMessage != null) {
        AlertDialog(
            onDismissRequest = viewModel::dismissError,
            title = { Text("Terjadi Kesalahan") },
            text = { Text(state.errorMessage) },
            confirmButton = {
                TextButton(onClick = viewModel::dismissError) { Text("OK") }
            }
        )
    }
}
