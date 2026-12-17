package com.ecosystemku.costumestudio

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.viewmodel.compose.viewModel
import com.ecosystemku.costumestudio.ui.EditorScreen
import com.ecosystemku.costumestudio.ui.EditorViewModel
import com.ecosystemku.costumestudio.ui.ProjectListScreen

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                val vm: EditorViewModel = viewModel()
                val state by vm.uiState.collectAsState()

                if (state.activeProject == null) {
                    ProjectListScreen(
                        projects = state.projects,
                        errorMessage = state.errorMessage,
                        onDismissError = vm::dismissError,
                        onCreateFromZip = vm::createProjectFromZip,
                        onOpenProject = vm::openProject,
                        onDuplicateProject = vm::duplicateProject,
                        onDeleteProject = vm::deleteProject
                    )
                } else {
                    EditorScreen(
                        state = state,
                        renderer = vm.previewRenderer,
                        viewModel = vm
                    )
                }
            }
        }
    }
}
