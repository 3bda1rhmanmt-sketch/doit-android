plugins { id("com.android.application") }

android {
    namespace = "app.doit"
    compileSdk = 35

    defaultConfig {
        applicationId = "app.doit"
        minSdk = 26
        targetSdk = 34
        versionCode = 1
        versionName = "0.1.0"
    }
    // Signed with the throwaway debug key for now: each new build needs the old one uninstalled first.
    buildTypes { release { signingConfig = signingConfigs.getByName("debug") } }
    packaging { jniLibs { useLegacyPackaging = true } }
}
