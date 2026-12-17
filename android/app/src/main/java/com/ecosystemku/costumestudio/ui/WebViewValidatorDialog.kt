package com.ecosystemku.costumestudio.ui

import android.annotation.SuppressLint
import android.graphics.Color
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.webkit.WebViewAssetLoader
import java.io.File

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebViewValidatorDialog(
    modelDirPath: String,
    onDismiss: () -> Unit
) {
    var statusText by remember { mutableStateOf("Memuat di Cubism 4 WebView...") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Validasi Runtime Cubism 4") },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                Text(statusText, style = MaterialTheme.typography.labelMedium)
                Spacer(Modifier.height(8.dp))
                AndroidView(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(340.dp),
                    factory = { ctx ->
                        val modelDir = File(modelDirPath)
                        val assetLoader = WebViewAssetLoader.Builder()
                            .addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(ctx))
                            .addPathHandler(
                                "/model/",
                                WebViewAssetLoader.InternalStoragePathHandler(ctx, modelDir)
                            )
                            .build()

                        WebView(ctx).apply {
                            layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT
                            )
                            setBackgroundColor(Color.parseColor("#13151A"))
                            settings.apply {
                                javaScriptEnabled = true
                                domStorageEnabled = true
                                allowFileAccess = false
                                allowContentAccess = false
                                cacheMode = WebSettings.LOAD_NO_CACHE
                            }
                            addJavascriptInterface(
                                object {
                                    @JavascriptInterface
                                    fun onStatus(msg: String) {
                                        post { statusText = msg }
                                    }
                                },
                                "ValidatorBridge"
                            )
                            webChromeClient = object : WebChromeClient() {
                                override fun onConsoleMessage(cm: ConsoleMessage): Boolean {
                                    if (cm.messageLevel() == ConsoleMessage.MessageLevel.ERROR) {
                                        post { statusText = "WebView Error: ${cm.message()}" }
                                    }
                                    return true
                                }
                            }
                            webViewClient = object : WebViewClient() {
                                override fun shouldInterceptRequest(
                                    view: WebView,
                                    request: WebResourceRequest
                                ): WebResourceResponse? = assetLoader.shouldInterceptRequest(request.url)
                            }
                            loadUrl("https://appassets.androidplatform.net/assets/validator/validator.html")
                        }
                    }
                )
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Tutup") }
        }
    )
}
