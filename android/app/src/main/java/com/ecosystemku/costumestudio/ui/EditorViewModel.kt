package com.ecosystemku.costumestudio.ui

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.ecosystemku.costumestudio.core.CostumeCoreBridge
import com.ecosystemku.costumestudio.core.FramePacket
import com.ecosystemku.costumestudio.data.ProjectRepository
import com.ecosystemku.costumestudio.gl.CameraState
import com.ecosystemku.costumestudio.gl.Live2DPreviewRenderer
import com.ecosystemku.costumestudio.model.AttachTarget
import com.ecosystemku.costumestudio.model.CostumeItem
import com.ecosystemku.costumestudio.model.CostumeProject
import com.ecosystemku.costumestudio.model.DrawAnchorSide
import com.ecosystemku.costumestudio.model.DrawOrderAnchor
import com.ecosystemku.costumestudio.model.ExportReport
import com.ecosystemku.costumestudio.model.ItemTransform
import com.ecosystemku.costumestudio.model.MeshPreset
import com.ecosystemku.costumestudio.model.ModelSummary
import com.ecosystemku.costumestudio.model.PsdLayerInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.UUID
import kotlin.math.sin

data class EditorUiState(
    val projects: List<CostumeProject> = emptyList(),
    val activeProject: CostumeProject? = null,
    val modelSummary: ModelSummary? = null,
    val selectedItemId: String? = null,
    val showGizmo: Boolean = true,
    val camera: CameraState = CameraState(),
    val paramValues: Map<String, Float> = emptyMap(),
    val canUndo: Boolean = false,
    val canRedo: Boolean = false,
    val isBusy: Boolean = false,
    val busyMessage: String? = null,
    val errorMessage: String? = null,
    val psdImportPath: String? = null,
    val psdLayers: List<PsdLayerInfo> = emptyList(),
    val exportReport: ExportReport? = null,
    val validatorModelDir: String? = null,
    val isPreviewPlaying: Boolean = false
)

class EditorViewModel(application: Application) : AndroidViewModel(application) {

    private val repo = ProjectRepository(File(application.filesDir, "projects"))
    private val _uiState = MutableStateFlow(EditorUiState(projects = repo.listProjects()))
    val uiState: StateFlow<EditorUiState> = _uiState.asStateFlow()

    private val undoStack = ArrayDeque<CostumeProject>()
    private val redoStack = ArrayDeque<CostumeProject>()

    @Volatile
    private var sessionHandle: Long = 0L

    @Volatile
    private var currentParams: Map<String, Float> = emptyMap()

    @Volatile
    private var previewPlaying: Boolean = false

    @Volatile
    private var previewTimeSec: Float = 0f

    private var applyJob: Job? = null

    val previewRenderer = Live2DPreviewRenderer { dt ->
        val h = sessionHandle
        if (h == 0L) {
            null
        } else {
            val params = if (previewPlaying) {
                previewTimeSec += dt
                buildIdlePreviewParams(previewTimeSec)
            } else {
                currentParams
            }
            CostumeCoreBridge.evaluateFrame(h, params, dt)
        }
    }

    fun refreshProjects() {
        _uiState.update { it.copy(projects = repo.listProjects()) }
    }

    fun dismissError() {
        _uiState.update { it.copy(errorMessage = null) }
    }

    fun dismissExportReport() {
        _uiState.update { it.copy(exportReport = null) }
    }

    fun dismissValidator() {
        _uiState.update { it.copy(validatorModelDir = null) }
    }

    fun createProjectFromZip(name: String, uri: Uri) {
        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Mengimpor model ZIP...") }
            val result = withContext(Dispatchers.IO) {
                getApplication<Application>().contentResolver.openInputStream(uri)?.use { stream ->
                    repo.createProjectFromZip(name, stream)
                } ?: Result.failure(IllegalStateException("Tidak dapat membuka file ZIP"))
            }
            result.fold(
                onSuccess = { project ->
                    _uiState.update {
                        it.copy(
                            projects = repo.listProjects(),
                            isBusy = false,
                            busyMessage = null
                        )
                    }
                    openProject(project)
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Gagal impor ZIP"
                        )
                    }
                }
            )
        }
    }

    fun duplicateProject(project: CostumeProject) {
        viewModelScope.launch(Dispatchers.IO) {
            repo.duplicateProject(project.id, "${project.name} (Salinan)")
            refreshProjects()
        }
    }

    fun deleteProject(project: CostumeProject) {
        viewModelScope.launch(Dispatchers.IO) {
            repo.deleteProject(project.id)
            refreshProjects()
        }
    }

    fun openProject(project: CostumeProject) {
        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Memuat rig .moc3...") }
            undoStack.clear()
            redoStack.clear()

            val loaded = withContext(Dispatchers.IO) {
                destroySessionLocked()
                val handle = CostumeCoreBridge.createSession(project.baseModelDir)
                if (handle == 0L) {
                    return@withContext Result.failure<Pair<Long, ModelSummary>>(
                        IllegalStateException("Gagal membuka model di ${project.baseModelDir}")
                    )
                }
                val summary = CostumeCoreBridge.getSessionSummary(handle).getOrElse {
                    CostumeCoreBridge.destroySession(handle)
                    return@withContext Result.failure(it)
                }
                CostumeCoreBridge.updateProjectOnSession(handle, project).getOrElse {
                    CostumeCoreBridge.destroySession(handle)
                    return@withContext Result.failure(it)
                }
                val baseTex = CostumeCoreBridge.getBaseTexturePaths(handle)
                val customAtlas = CostumeCoreBridge.getCustomAtlasPages(handle)
                previewRenderer.setBaseTextures(baseTex)
                previewRenderer.setCustomAtlasPages(customAtlas)
                Result.success(handle to summary)
            }

            loaded.fold(
                onSuccess = { (handle, summary) ->
                    sessionHandle = handle
                    val defaults = summary.parameters.associate { it.id to it.default }
                    currentParams = defaults
                    previewPlaying = false
                    previewTimeSec = 0f
                    _uiState.update {
                        it.copy(
                            activeProject = project,
                            modelSummary = summary,
                            selectedItemId = project.customItems.firstOrNull()?.id,
                            paramValues = defaults,
                            camera = CameraState(),
                            canUndo = false,
                            canRedo = false,
                            isBusy = false,
                            busyMessage = null,
                            isPreviewPlaying = false
                        )
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Gagal membuka proyek"
                        )
                    }
                }
            )
        }
    }

    fun closeEditor() {
        applyJob?.cancel()
        previewPlaying = false
        previewTimeSec = 0f
        viewModelScope.launch(Dispatchers.IO) {
            destroySessionLocked()
        }
        _uiState.update {
            it.copy(
                activeProject = null,
                modelSummary = null,
                selectedItemId = null,
                isPreviewPlaying = false,
                projects = repo.listProjects()
            )
        }
    }

    private fun destroySessionLocked() {
        val h = sessionHandle
        sessionHandle = 0L
        if (h != 0L) CostumeCoreBridge.destroySession(h)
    }

    fun setCamera(camera: CameraState) {
        previewRenderer.camera = camera
        _uiState.update { it.copy(camera = camera) }
    }

    fun resetCamera() = setCamera(CameraState())

    fun toggleGizmo() {
        _uiState.update { it.copy(showGizmo = !it.showGizmo) }
    }

    fun selectItem(itemId: String?) {
        _uiState.update { it.copy(selectedItemId = itemId) }
    }

    fun togglePreviewPlay() {
        val next = !previewPlaying
        if (next) previewTimeSec = 0f
        previewPlaying = next
        _uiState.update { it.copy(isPreviewPlaying = next) }
    }

    private fun buildIdlePreviewParams(t: Float): Map<String, Float> {
        val base = currentParams
        if (base.isEmpty()) return base
        val paramBounds = _uiState.value.modelSummary?.parameters?.associateBy { it.id } ?: emptyMap()
        val out = base.toMutableMap()
        fun setIfPresent(value: Float, vararg ids: String) {
            for (k in base.keys) {
                if (ids.any { it.equals(k, ignoreCase = true) }) {
                    val info = paramBounds[k]
                    out[k] = if (info != null) value.coerceIn(info.min, info.max) else value
                }
            }
        }
        setIfPresent(sin(t * 2.2f) * 0.5f + 0.5f, "PARAM_BREATH", "ParamBreath")
        setIfPresent(sin(t * 1.15f) * 18f, "PARAM_ANGLE_X", "ParamAngleX")
        setIfPresent(sin(t * 0.85f) * 9f, "PARAM_ANGLE_Y", "ParamAngleY")
        setIfPresent(sin(t * 0.7f) * 6f, "PARAM_ANGLE_Z", "ParamAngleZ")
        setIfPresent(sin(t * 0.9f) * 7f, "PARAM_BODY_ANGLE_X", "ParamBodyAngleX")
        setIfPresent(sin(t * 1.1f) * 3.5f, "PARAM_BODY_ANGLE_Y", "ParamBodyAngleY")
        setIfPresent(sin(t * 1.2f) * 3.5f, "PARAM_SHOULDER_R_ROTATE", "ParamShoulderR")
        setIfPresent(sin(t * 1.2f) * 3.5f, "PARAM_SHOULDER_L_ROTATE", "ParamShoulderL")
        setIfPresent((sin(t * 1.2f) * 0.5f + 0.5f) * 2.5f, "PARAM_ARM_R_ROTATE", "ParamArmR", "ParamArmRRotate")
        setIfPresent((sin(t * 1.2f + 0.4f) * 0.5f + 0.5f) * 2.5f, "PARAM_ARM_L_ROTATE", "ParamArmL", "ParamArmLRotate")
        return out
    }

    fun setParamValue(paramId: String, value: Float) {
        previewPlaying = false
        val next = currentParams.toMutableMap()
        next[paramId] = value
        currentParams = next
        _uiState.update { it.copy(paramValues = next, isPreviewPlaying = false) }
    }

    fun resetPoseNeutral() {
        previewPlaying = false
        val defaults = _uiState.value.modelSummary?.parameters?.associate { it.id to it.default } ?: return
        currentParams = defaults
        _uiState.update { it.copy(paramValues = defaults, isPreviewPlaying = false) }
    }

    fun togglePartHidden(partId: String) {
        mutateProject { proj ->
            val next = proj.hiddenPartIds.toMutableList()
            if (partId in next) next.remove(partId) else next.add(partId)
            proj.copy(hiddenPartIds = next)
        }
    }

    fun toggleMeshHidden(meshId: String) {
        mutateProject { proj ->
            val next = proj.hiddenMeshIds.toMutableList()
            if (meshId in next) next.remove(meshId) else next.add(meshId)
            proj.copy(hiddenMeshIds = next)
        }
    }

    fun toggleQuickHideOldClothes() {
        val summary = _uiState.value.modelSummary ?: return
        val clothingPartIds = summary.parts
            .map { it.id }
            .filter {
                it.contains("UpperBody", ignoreCase = true) ||
                    it.contains("LowerBody", ignoreCase = true) ||
                    it.contains("Cloth", ignoreCase = true) ||
                    it.contains("Dress", ignoreCase = true) ||
                    it.contains("Skirt", ignoreCase = true)
            }
        mutateProject { proj ->
            val allHidden = clothingPartIds.isNotEmpty() && clothingPartIds.all { it in proj.hiddenPartIds }
            val next = proj.hiddenPartIds.toMutableSet()
            if (allHidden) next.removeAll(clothingPartIds.toSet()) else next.addAll(clothingPartIds)
            proj.copy(hiddenPartIds = next.toList())
        }
    }

    fun importPngItem(uri: Uri) {
        val proj = _uiState.value.activeProject ?: return
        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Memproses gambar PNG...") }
            val res = withContext(Dispatchers.IO) {
                val itemsDir = repo.itemsDir(proj.id)
                val itemId = UUID.randomUUID().toString().take(8)
                val rawTemp = File(itemsDir, "raw_$itemId.tmp")
                val finalPng = File(itemsDir, "item_$itemId.png")
                getApplication<Application>().contentResolver.openInputStream(uri)?.use { input ->
                    rawTemp.outputStream().use { out -> input.copyTo(out) }
                } ?: return@withContext Result.failure<CostumeItem>(IllegalStateException("Gagal membaca gambar"))

                val maxItemSide = (proj.maxAtlasSize.coerceIn(512, 2048) - 16).coerceAtLeast(64)
                val sizeRes = CostumeCoreBridge.normalizePng(
                    rawTemp.absolutePath,
                    finalPng.absolutePath,
                    maxItemSide
                )
                rawTemp.delete()
                sizeRes.map {
                    val bodyPart = _uiState.value.modelSummary?.parts?.find { p ->
                        p.id.contains("UpperBody", ignoreCase = true)
                    }
                    CostumeItem(
                        id = itemId,
                        name = "Item ${proj.customItems.size + 1}",
                        sourcePngPath = finalPng.absolutePath,
                        transform = ItemTransform(
                            centerX = bodyPart?.centerX ?: 0f,
                            centerY = bodyPart?.centerY ?: -500f,
                            scaleX = 1.0f,
                            scaleY = 1.0f
                        ),
                        attachTarget = AttachTarget.BODY,
                        meshPreset = MeshPreset.STANDARD,
                        drawOrderAnchor = DrawOrderAnchor(
                            side = DrawAnchorSide.AFTER,
                            partId = bodyPart?.id ?: "PartUpperBody",
                            value = 520f
                        )
                    )
                }
            }
            res.fold(
                onSuccess = { newItem ->
                    _uiState.update { it.copy(isBusy = false, busyMessage = null, selectedItemId = newItem.id) }
                    mutateProject { it.copy(customItems = it.customItems + newItem) }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Gagal memproses PNG"
                        )
                    }
                }
            )
        }
    }

    fun openPsdPicker(uri: Uri) {
        val proj = _uiState.value.activeProject ?: return
        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Membaca layer .psd...") }
            val res = withContext(Dispatchers.IO) {
                val psdTemp = File(repo.itemsDir(proj.id), "import_source.psd")
                getApplication<Application>().contentResolver.openInputStream(uri)?.use { input ->
                    psdTemp.outputStream().use { out -> input.copyTo(out) }
                } ?: return@withContext Result.failure<Pair<String, List<PsdLayerInfo>>>(
                    IllegalStateException("Gagal membaca file PSD")
                )
                CostumeCoreBridge.listPsdLayers(psdTemp.absolutePath).map { psdTemp.absolutePath to it }
            }
            res.fold(
                onSuccess = { (path, layers) ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            psdImportPath = path,
                            psdLayers = layers
                        )
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Gagal membaca PSD"
                        )
                    }
                }
            )
        }
    }

    fun cancelPsdPicker() {
        _uiState.update { it.copy(psdImportPath = null, psdLayers = emptyList()) }
    }

    fun confirmPsdLayers(selectedIndices: List<Int>) {
        val proj = _uiState.value.activeProject ?: return
        val psdPath = _uiState.value.psdImportPath ?: return
        val summary = _uiState.value.modelSummary ?: return
        cancelPsdPicker()
        if (selectedIndices.isEmpty()) return

        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Mengekstrak layer PSD...") }
            val res = withContext(Dispatchers.IO) {
                val maxItemSide = (proj.maxAtlasSize.coerceIn(512, 2048) - 16).coerceAtLeast(64)
                CostumeCoreBridge.extractPsdLayers(
                    psdPath = psdPath,
                    indices = selectedIndices.toIntArray(),
                    outDir = repo.itemsDir(proj.id).absolutePath,
                    maxSide = maxItemSide,
                    canvasWidth = summary.canvas.width,
                    canvasHeight = summary.canvas.height
                )
            }
            res.fold(
                onSuccess = { extracted ->
                    val newItems = extracted.map { layer ->
                        CostumeItem(
                            id = UUID.randomUUID().toString().take(8),
                            name = layer.name,
                            sourcePngPath = layer.pngPath,
                            transform = ItemTransform(
                                centerX = layer.suggestedCenterX,
                                centerY = layer.suggestedCenterY
                            ),
                            attachTarget = AttachTarget.BODY,
                            meshPreset = MeshPreset.STANDARD
                        )
                    }
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            selectedItemId = newItems.lastOrNull()?.id ?: it.selectedItemId
                        )
                    }
                    if (newItems.isNotEmpty()) {
                        mutateProject { it.copy(customItems = it.customItems + newItems) }
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Gagal ekstrak PSD"
                        )
                    }
                }
            )
        }
    }

    fun transformSelectedItem(dxModel: Float, dyModel: Float, scaleFactor: Float, rotationDeltaDeg: Float) {
        val selectedId = _uiState.value.selectedItemId ?: return
        mutateProject(recordUndo = false, debounceMs = 120L) { proj ->
            proj.copy(
                customItems = proj.customItems.map { item ->
                    if (item.id != selectedId) item
                    else {
                        val t = item.transform
                        item.copy(
                            transform = t.copy(
                                centerX = t.centerX + dxModel,
                                centerY = t.centerY + dyModel,
                                scaleX = (t.scaleX * scaleFactor).coerceIn(0.1f, 8f),
                                scaleY = (t.scaleY * scaleFactor).coerceIn(0.1f, 8f),
                                rotationDeg = (t.rotationDeg + rotationDeltaDeg) % 360f
                            )
                        )
                    }
                }
            )
        }
    }

    fun updateItem(itemId: String, transform: (CostumeItem) -> CostumeItem) {
        mutateProject { proj ->
            proj.copy(customItems = proj.customItems.map { if (it.id == itemId) transform(it) else it })
        }
    }

    fun moveItemOrder(itemId: String, delta: Int) {
        mutateProject { proj ->
            val list = proj.customItems.toMutableList()
            val idx = list.indexOfFirst { it.id == itemId }
            val nextIdx = (idx + delta).coerceIn(0, list.lastIndex)
            if (idx >= 0 && nextIdx != idx) {
                val moved = list.removeAt(idx)
                list.add(nextIdx, moved)
            }
            proj.copy(customItems = list)
        }
    }

    fun removeItem(itemId: String) {
        mutateProject { proj ->
            proj.copy(customItems = proj.customItems.filterNot { it.id == itemId })
        }
        if (_uiState.value.selectedItemId == itemId) {
            _uiState.update { it.copy(selectedItemId = _uiState.value.activeProject?.customItems?.firstOrNull()?.id) }
        }
    }

    fun snapSelectedToCenter() {
        val selectedId = _uiState.value.selectedItemId ?: return
        val bodyPart = _uiState.value.modelSummary?.parts?.find { p ->
            p.id.contains("UpperBody", ignoreCase = true)
        }
        updateItem(selectedId) {
            it.copy(transform = it.transform.copy(centerX = bodyPart?.centerX ?: 0f, centerY = bodyPart?.centerY ?: -500f))
        }
    }

    fun resetSelectedTransform() {
        val selectedId = _uiState.value.selectedItemId ?: return
        updateItem(selectedId) {
            it.copy(transform = ItemTransform(), mirrorX = false)
        }
    }

    fun undo() {
        val current = _uiState.value.activeProject ?: return
        val prev = undoStack.removeLastOrNull() ?: return
        redoStack.addLast(current)
        applyProjectUpdate(prev)
    }

    fun redo() {
        val current = _uiState.value.activeProject ?: return
        val next = redoStack.removeLastOrNull() ?: return
        undoStack.addLast(current)
        applyProjectUpdate(next)
    }

    private fun mutateProject(
        recordUndo: Boolean = true,
        debounceMs: Long = 0L,
        transform: (CostumeProject) -> CostumeProject
    ) {
        val current = _uiState.value.activeProject ?: return
        val next = transform(current)
        if (next == current) return
        if (recordUndo) {
            undoStack.addLast(current)
            if (undoStack.size > 30) undoStack.removeFirst()
            redoStack.clear()
        }
        applyProjectUpdate(next, debounceMs)
    }

    private fun applyProjectUpdate(project: CostumeProject, debounceMs: Long = 0L) {
        _uiState.update {
            it.copy(
                activeProject = project,
                canUndo = undoStack.isNotEmpty(),
                canRedo = redoStack.isNotEmpty()
            )
        }
        applyJob?.cancel()
        applyJob = viewModelScope.launch(Dispatchers.IO) {
            if (debounceMs > 0L) delay(debounceMs)
            val saved = repo.saveProject(project)
            val h = sessionHandle
            if (h != 0L) {
                CostumeCoreBridge.updateProjectOnSession(h, saved).onSuccess {
                    previewRenderer.setCustomAtlasPages(CostumeCoreBridge.getCustomAtlasPages(h))
                }.onFailure { err ->
                    _uiState.update { it.copy(errorMessage = err.message) }
                }
            }
            _uiState.update { it.copy(activeProject = saved) }
        }
    }

    fun exportToSafUri(uri: Uri, atlasSize: Int) {
        val proj = _uiState.value.activeProject ?: return
        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Mengekspor .moc3 v4.2 & paket .zip...") }
            val res = withContext(Dispatchers.IO) {
                val updated = repo.saveProject(proj.copy(maxAtlasSize = atlasSize))
                val tmpZip = File(getApplication<Application>().cacheDir, "${updated.id}_export.zip")
                CostumeCoreBridge.exportZip(updated.baseModelDir, updated, tmpZip.absolutePath).map { report ->
                    getApplication<Application>().contentResolver.openOutputStream(uri)?.use { out ->
                        tmpZip.inputStream().use { inp -> inp.copyTo(out) }
                    } ?: error("Tidak dapat menulis ke tujuan SAF")
                    tmpZip.delete()
                    report
                }
            }
            res.fold(
                onSuccess = { report ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            exportReport = report
                        )
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Ekspor gagal"
                        )
                    }
                }
            )
        }
    }

    fun runCubismWebValidator() {
        val proj = _uiState.value.activeProject ?: return
        viewModelScope.launch {
            _uiState.update { it.copy(isBusy = true, busyMessage = "Menyiapkan pratinjau Cubism 4...") }
            val res = withContext(Dispatchers.IO) {
                val valDir = File(getApplication<Application>().filesDir, "validator_model")
                valDir.deleteRecursively()
                valDir.mkdirs()
                val tmpZip = File(getApplication<Application>().cacheDir, "${proj.id}_val.zip")
                CostumeCoreBridge.exportZip(proj.baseModelDir, proj, tmpZip.absolutePath).map {
                    tmpZip.inputStream().use { ProjectRepository.extractZipSafely(it, valDir) }
                    tmpZip.delete()
                    valDir.absolutePath
                }
            }
            res.fold(
                onSuccess = { dir ->
                    _uiState.update {
                        it.copy(isBusy = false, busyMessage = null, validatorModelDir = dir)
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isBusy = false,
                            busyMessage = null,
                            errorMessage = err.message ?: "Validasi gagal"
                        )
                    }
                }
            )
        }
    }

    override fun onCleared() {
        super.onCleared()
        val h = sessionHandle
        sessionHandle = 0L
        if (h != 0L) CostumeCoreBridge.destroySession(h)
    }
}
