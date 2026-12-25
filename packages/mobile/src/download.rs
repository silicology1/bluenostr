use api::FileSaver;

/// Mobile saver: on Android, writes the file to the public Downloads folder
/// via MediaStore (no storage permission needed on API 29+).
#[derive(Clone, Default)]
pub struct MobileFileSaver;

impl MobileFileSaver {
    pub fn new() -> Self {
        Self
    }
}

impl FileSaver for MobileFileSaver {
    fn save(&self, filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
        android_downloads::save(filename, mime, bytes)
    }
}

#[cfg(target_os = "android")]
mod android_downloads {
    use jni::objects::{JObject, JValue};
    use jni::{jni_sig, jni_str, Env, JavaVM};
    use std::fmt;

    #[derive(Debug)]
    struct SaveError(String);

    impl fmt::Display for SaveError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&self.0)
        }
    }

    impl From<jni::errors::Error> for SaveError {
        fn from(e: jni::errors::Error) -> Self {
            Self(format!("Android MediaStore call failed: {e}"))
        }
    }

    trait JniResultExt<T> {
        fn jni(self, what: &str) -> Result<T, SaveError>;
    }

    impl<T, E: fmt::Display> JniResultExt<T> for Result<T, E> {
        fn jni(self, what: &str) -> Result<T, SaveError> {
            self.map_err(|e| SaveError(format!("Android MediaStore {what} failed: {e}")))
        }
    }

    fn vm() -> Result<JavaVM, String> {
        if let Ok(vm) = JavaVM::singleton() {
            return Ok(vm);
        }
        let ctx = ndk_context::android_context();
        // `from_raw` only stores the pointer in jni's process-wide singleton.
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        Ok(vm)
    }

    pub fn save(filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
        let vm = vm()?;
        vm.attach_current_thread(|env| save_in(env, filename, mime, bytes))
            .map_err(|e: SaveError| e.0)
    }

    fn save_in(
        env: &mut Env<'_>,
        filename: &str,
        mime: &str,
        bytes: &[u8],
    ) -> Result<(), SaveError> {
        let ctx = ndk_context::android_context();
        // The context is an Activity; it lives as long as the app process.
        let activity = unsafe { JObject::from_raw(env, ctx.context().cast()) };

        let resolver = env
            .call_method(
                &activity,
                jni_str!("getContentResolver"),
                jni_sig!("()Landroid/content/ContentResolver;"),
                &[],
            )
            .jni("getContentResolver")?
            .l()
            .jni("ContentResolver result")?;

        let values = env
            .new_object(
                jni_str!("android/content/ContentValues"),
                jni_sig!("()V"),
                &[],
            )
            .jni("create ContentValues")?;

        let key_name = env.new_string("_display_name").jni("key _display_name")?;
        let val_name = env.new_string(filename).jni("value filename")?;
        let key_mime = env.new_string("_mime_type").jni("key _mime_type")?;
        let val_mime = env.new_string(mime).jni("value mime")?;
        let key_path = env.new_string("relative_path").jni("key relative_path")?;
        // Environment.DIRECTORY_DOWNLOADS
        let val_path = env.new_string("Download").jni("value Download")?;

        let put_sig = jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V");
        for (key, val) in [
            (&key_name, &val_name),
            (&key_mime, &val_mime),
            (&key_path, &val_path),
        ] {
            env.call_method(
                &values,
                jni_str!("put"),
                put_sig.clone(),
                &[
                    JValue::Object(key.as_ref()),
                    JValue::Object(val.as_ref()),
                ],
            )
            .jni("ContentValues.put")?;
        }

        let collection = env
            .get_static_field(
                jni_str!("android/provider/MediaStore$Downloads"),
                jni_str!("EXTERNAL_CONTENT_URI"),
                jni_sig!("Landroid/net/Uri;"),
            )
            .jni("read MediaStore.Downloads.EXTERNAL_CONTENT_URI")?
            .l()
            .jni("EXTERNAL_CONTENT_URI value")?;

        let uri = env
            .call_method(
                &resolver,
                jni_str!("insert"),
                jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;"),
                &[
                    JValue::Object(collection.as_ref()),
                    JValue::Object(values.as_ref()),
                ],
            )
            .jni("ContentResolver.insert")?
            .l()
            .jni("ContentResolver.insert result")?;

        if uri.as_raw().is_null() {
            return Err(SaveError("ContentResolver.insert returned null".into()));
        }

        let stream = env
            .call_method(
                &resolver,
                jni_str!("openOutputStream"),
                jni_sig!("(Landroid/net/Uri;)Ljava/io/OutputStream;"),
                &[JValue::Object(uri.as_ref())],
            )
            .jni("ContentResolver.openOutputStream")?
            .l()
            .jni("openOutputStream result")?;

        let data = env
            .byte_array_from_slice(bytes)
            .jni("create byte array")?;
        env.call_method(
            &stream,
            jni_str!("write"),
            jni_sig!("([B)V"),
            &[JValue::Object(data.as_ref())],
        )
        .jni("OutputStream.write")?;
        env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])
            .jni("OutputStream.close")?;

        Ok(())
    }
}

/// Non-Android stub so the mobile crate compiles on other targets.
#[cfg(not(target_os = "android"))]
mod android_downloads {
    pub fn save(_filename: &str, _mime: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("Saving files is only available on Android".into())
    }
}
