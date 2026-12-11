import java.util.Properties

plugins {
    id("com.android.application")
}

// A release key, when `keystore.properties` (never in Git) names one: storeFile,
// storePassword, keyAlias, keyPassword. Without it the release APK is signed with the
// debug key, which is enough for sideloading (mobile/README.md, "Release key").
val releaseKey = rootProject.file("keystore.properties").takeIf { it.isFile }?.let { file ->
    Properties().apply { file.inputStream().use { load(it) } }
}

android {
    namespace = "app.globecraft.mobile"
    compileSdk = 36
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "app.globecraft.mobile"
        minSdk = 30
        targetSdk = 36
        versionCode = 14
        versionName = "0.7.0-preview14"
        ndk { abiFilters += listOf("arm64-v8a") }
    }

    signingConfigs {
        if (releaseKey != null) {
            create("release") {
                storeFile = rootProject.file(releaseKey.getProperty("storeFile"))
                storePassword = releaseKey.getProperty("storePassword")
                keyAlias = releaseKey.getProperty("keyAlias")
                keyPassword = releaseKey.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // Must be the version of `rustls-platform-verifier-android` in Cargo.lock: the Rust
    // crate calls into these classes over JNI.
    implementation("org.rustls:rustls-platform-verifier:0.2.0")
}
