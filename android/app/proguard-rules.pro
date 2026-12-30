# Keep JNA & UniFFI bindings intact under R8 minification
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { *; }
-keep class uniffi.rustflix_core.** { *; }
-keepclassmembers class uniffi.rustflix_core.** { *; }
-dontwarn com.sun.jna.**
-dontwarn java.awt.**
