use super::*;

// The active profile lives in Settings, including any edits made by AutoEQ.
// Keep only inactive profiles here. CPAL exposes device names on all hosts.
pub(super) type Profiles = BTreeMap<String, ([i8; 10], i8)>;

impl State {
    fn output_key(&self) -> String {
        self.settings
            .device
            .as_ref()
            .or(self.system_device.as_ref())
            .cloned()
            .unwrap_or_default()
    }

    fn recall_eq(&mut self, previous: String) {
        let current = self.output_key();
        if previous == current {
            return;
        }
        let p = &mut self.settings;
        p.output_eq.insert(previous, (p.gains, p.preamp));
        (p.gains, p.preamp) = p.output_eq.remove(&current).unwrap_or_default();
    }

    pub(super) fn save_outputs(&self, data: &mut Snapshot) {
        if !self.settings.output_rates.is_empty() {
            data.insert(
                "output-rates-v1".into(),
                self.settings.output_rates.to_prefs_value().unwrap(),
            );
        }
        if let Some(name) = &self.settings.device {
            data.insert("output-device".into(), name.to_prefs_value().unwrap());
        }
        let profiles = (self.output_key(), &self.settings.output_eq);
        data.insert("output-eq-v1".into(), profiles.to_prefs_value().unwrap());
    }

    pub(super) fn restore_outputs(&mut self, data: &Snapshot, system: Option<String>) {
        self.system_device = system;
        self.settings.device = data.get("output-device").and_then(String::from_prefs_value);
        self.settings.output_rates = data
            .get("output-rates-v1")
            .and_then(BTreeMap::from_prefs_value)
            .unwrap_or_default();
        self.settings
            .output_rates
            .retain(|name, rate| !name.is_empty() && (8_000..=768_000).contains(rate));
        if let Some((previous, mut profiles)) = data
            .get("output-eq-v1")
            .and_then(<(String, Profiles)>::from_prefs_value)
        {
            profiles.retain(|_, (gains, preamp)| {
                (-24..=12).contains(preamp) && gains.iter().all(|gain| (-12..=12).contains(gain))
            });
            self.settings.output_eq = profiles;
            self.recall_eq(previous);
        }
        if let Some(output) = &self.output {
            output.configure_device(self.settings.device.clone(), self.output_rate());
            if let Some(handle) = self.handle.clone() {
                output.watch_default(self.system_device.clone(), move |name| {
                    handle.update(move |s, _| s.system_output_changed(name));
                });
            }
        }
    }

    fn system_output_changed(&mut self, name: Option<String>) {
        let previous = self.output_key();
        self.system_device = name;
        if self.settings.device.is_none() && self.output_key() != previous {
            self.apply_output(previous);
        }
        if matches!(
            self.pages.current(),
            Some(crate::pages::Route::Output | crate::pages::Route::OutputRate)
        ) {
            self.refresh_outputs();
        }
    }

    pub(crate) fn choose_device(&mut self, name: Option<String>) {
        let previous = self.output_key();
        self.settings.device = name;
        self.apply_output(previous);
    }

    pub(crate) fn output_rate(&self) -> Option<u32> {
        self.settings.output_rates.get(&self.output_key()).copied()
    }

    pub(crate) fn choose_rate(&mut self, rate: Option<u32>) {
        let name = self.output_key();
        if name.is_empty() || rate == self.output_rate() {
            return;
        }
        if let Some(rate) = rate {
            self.settings.output_rates.insert(name.clone(), rate);
        } else {
            self.settings.output_rates.remove(&name);
        }
        self.apply_output(name);
    }

    fn apply_output(&mut self, previous: String) {
        self.recall_eq(previous);
        if let Some(output) = &self.output {
            output.configure_device(self.settings.device.clone(), self.output_rate());
        }
        // Publish the new EQ before asking the transport to reopen the stream.
        self.save_settings();
        if self.player.has_session {
            self.seek(self.player.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_restore_tuning_across_system_changes_and_relaunch() {
        let speakers = Some("Speakers".to_owned());
        let headphones = Some("Headphones".to_owned());
        let mut s = State::default();
        s.settings.gains = [1; 10];
        s.restore_outputs(&Snapshot::new(), speakers.clone());
        s.settings.wave_seek = true;
        s.system_output_changed(headphones.clone());
        assert_eq!(s.settings.gains, [0; 10]);
        s.settings.gains = [4; 10];
        s.settings.preamp = -6;
        s.choose_rate(Some(96_000));
        s.choose_device(headphones.clone());
        s.system_output_changed(speakers.clone());
        assert_eq!(s.settings.preamp, -6);
        s.choose_device(None);
        assert_eq!(s.output_rate(), None);
        assert_eq!(s.settings.gains, [1; 10]);
        assert_eq!(s.settings.preamp, 0);

        let folder = std::env::temp_dir().join(format!("girabrani-output-{}", std::process::id()));
        let path = folder.join("prefs.json");
        assert!(session::Save::new(&s).write(&mut Prefs::at(&path), "first", &mut Snapshot::new()));
        let (data, _) = session::load(&Prefs::at(&path), "second");
        std::fs::remove_dir_all(folder).unwrap();
        let mut restored = State::default();
        restored.restore(&data);
        restored.restore_session(&data);
        restored.restore_outputs(&data, headphones.clone());
        assert_eq!(restored.output_rate(), Some(96_000));
        assert!(restored.settings.wave_seek);
        assert_eq!(restored.settings.gains, [4; 10]);
        assert_eq!(restored.settings.preamp, -6);
        restored.choose_device(speakers);
        assert_eq!(restored.settings.gains, [1; 10]);
        restored.settings.pane = Some(Pane::Sound);
        restored.reset_settings();
        restored.choose_device(headphones);
        assert_eq!(restored.output_rate(), None);
        assert_eq!(restored.settings.gains, [0; 10]);
        assert_eq!(restored.settings.preamp, 0);
    }
}
