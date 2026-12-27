use super::Progress;
use crate::android::with_host;
use jni::objects::{GlobalRef, JIntArray, JString, JValue};

pub struct Player(GlobalRef);

impl Player {
    pub fn new(id: &str) -> Option<Self> {
        let html = super::document(id)?;
        with_host(|env, host| {
            let document = env.auto_local(env.new_string(html)?);
            let video = env
                .call_method(
                    host,
                    "createVideo",
                    "(Ljava/lang/String;)Ldev/cmdrchara/girabrani/InlineVideo;",
                    &[JValue::Object(&document)],
                )?
                .l()?;
            let video = env.auto_local(video);
            if video.is_null() {
                return Ok(None);
            }
            Ok(Some(Self(env.new_global_ref(&video)?)))
        })
    }

    pub fn place(&self, rect: [f32; 4], radius: f32, top: f32, bottom: f32, scale: f32) {
        let [x, y, w, h] = rect;
        let args =
            [x, y, w, h, radius, top, bottom].map(|v| JValue::Int((v * scale).round() as i32));
        self.send("place", "(IIIIIII)V", &args);
    }

    pub fn progress(&self) -> Option<Progress> {
        with_host(|env, _| {
            let result = env.call_method(&self.0, "read", "()[I", &[])?.l()?;
            let array = env.auto_local(JIntArray::from(result));
            let mut values = [0; 3];
            env.get_int_array_region(&*array, 0, &mut values)?;
            let [state, elapsed, duration] = values;
            Ok((state != -3).then_some(Progress {
                elapsed: elapsed.max(0) as u32,
                duration: duration.max(0) as u32,
                playing: matches!(state, 1 | 3),
                failed: state == -2,
                tab_backward: None,
            }))
        })
    }

    pub fn metadata(&self) -> Option<(String, String)> {
        with_host(|env, _| {
            let value = env
                .call_method(&self.0, "metadata", "()Ljava/lang/String;", &[])?
                .l()?;
            if value.is_null() {
                return Ok(None);
            }
            let value = env.auto_local(JString::from(value));
            let json: String = env.get_string(&value)?.into();
            Ok(serde_json::from_str(&json).ok())
        })
    }

    pub fn play(&self, play: bool) {
        self.send("play", "(Z)V", &[JValue::Bool(play.into())]);
    }

    pub fn seek(&self, ms: u32) {
        self.send(
            "seek",
            "(I)V",
            &[JValue::Int(ms.min(i32::MAX as u32) as i32)],
        );
    }

    fn send(&self, method: &str, signature: &str, args: &[JValue]) {
        with_host(|env, _| env.call_method(&self.0, method, signature, args)?.v());
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send("close", "()V", &[]);
    }
}
