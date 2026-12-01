// Sybero Inteligence Pro — Mobile Edition. Desenvolvido por Marcelo de Oliveira Lima
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val brand = groovy.json.JsonSlurper().parse(rootProject.file("../../shared/brand/brand.json")) as Map<*, *>
val keyProps = Properties().apply { val f = rootProject.file("key.properties"); if (f.exists()) f.inputStream().use { load(it) } }

android {
    namespace = "com.sybero.inteligencepro"
    compileSdk = 35
    defaultConfig {
        applicationId = brand["android_application_id"] as String
        minSdk = 26 // Android 8.0
        targetSdk = 35
        versionCode = 1
        versionName = brand["version"] as String
        resourceConfigurations += listOf("pt-rBR", "en")
    }
    signingConfigs {
        create("release") {
            // Credenciais via key.properties local ou variáveis de ambiente do CI (nunca versionadas).
            val store = keyProps.getProperty("storeFile") ?: System.getenv("SYBERO_KEYSTORE")
            if (store != null) {
                storeFile = file(store)
                storePassword = keyProps.getProperty("storePassword") ?: System.getenv("SYBERO_KEYSTORE_PASSWORD")
                keyAlias = keyProps.getProperty("keyAlias") ?: System.getenv("SYBERO_KEY_ALIAS")
                keyPassword = keyProps.getProperty("keyPassword") ?: System.getenv("SYBERO_KEY_PASSWORD")
            }
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            if (signingConfigs.getByName("release").storeFile != null) signingConfig = signingConfigs.getByName("release")
        }
    }
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "armeabi-v7a", "x86_64")
            isUniversalApk = true
        }
    }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    kotlinOptions { jvmTarget = "17" }
    packaging { jniLibs { useLegacyPackaging = false } }
}

// Renomeia o APK universal para o nome oficial.
android.applicationVariants.all {
    outputs.all {
        val o = this as com.android.build.gradle.internal.api.BaseVariantOutputImpl
        val abi = o.getFilter("ABI")
        o.outputFileName = if (abi == null) "SyberoInteligencePro.apk" else "SyberoInteligencePro-$abi.apk"
    }
}

dependencies {
    implementation("androidx.recyclerview:recyclerview:1.3.2")
    // OCR opcional via Google Play Services (modelo baixado sob demanda; não infla o APK).
    implementation("com.google.android.gms:play-services-mlkit-text-recognition:19.0.1")
}
