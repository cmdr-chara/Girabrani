pub const BANDS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
use std::time::Duration;

/// Only paths from the bundled revision of the AutoEQ catalog are used here.
pub fn autoeq(revision: &str, path: &str) -> Option<(i8, [i8; 10])> {
    let model = path.rsplit('/').next()?;
    let url = format!(
        "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/{revision}/results/{path}/{model}%20FixedBandEQ.txt"
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into();
    let content = agent
        .get(url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(8192)
        .read_to_string()
        .ok()?;
    parse(&content)
}

fn parse(content: &str) -> Option<(i8, [i8; 10])> {
    let mut lines = content.lines().map(str::trim).filter(|s| !s.is_empty());
    let preamp = lines
        .next()?
        .strip_prefix("Preamp: ")?
        .strip_suffix(" dB")?
        .parse::<f32>()
        .ok()?;
    if !(-24.0..=12.0).contains(&preamp) {
        return None;
    }
    let mut gains = [0; 10];
    for (n, hz) in BANDS.into_iter().enumerate() {
        let prefix = format!("Filter {}: ON PK Fc {hz} Hz Gain ", n + 1);
        let gain = lines
            .next()?
            .strip_prefix(&prefix)?
            .strip_suffix(" dB Q 1.41")?
            .parse::<f32>()
            .ok()?;
        if !(-12.0..=12.0).contains(&gain) {
            return None;
        }
        gains[n] = gain.round() as i8;
    }
    lines
        .next()
        .is_none()
        .then_some((preamp.floor() as i8, gains))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_complete_fixed_band_profile() {
        let mut text = String::from("Preamp: -4.2 dB\n");
        for (n, hz) in BANDS.into_iter().enumerate() {
            assert!(parse(&text).is_none());
            text.push_str(&format!(
                "Filter {}: ON PK Fc {hz} Hz Gain 0.7 dB Q 1.41\n",
                n + 1
            ));
        }
        assert_eq!(parse(&text), Some((-5, [1; 10])));
        assert!(parse(&text.replace("0.7", "NaN")).is_none());
    }
}
