use crate::{
    anim::{ValueTrack, value_track},
    scene::Decoded,
};

/// A NiFlipController on a texturing property. Keep missing sources in place so
/// a broken texture reference cannot shift subsequent key indices.
#[derive(Clone, Debug)]
pub struct FlipController {
    pub slot: i64,
    pub sources: Vec<Option<String>>,
    frequency: f32,
    phase: f32,
    start: f32,
    duration: f32,
    delta: f32,
    track: Option<ValueTrack>,
}

impl FlipController {
    pub fn read(dec: &Decoded, index: i32) -> Option<Self> {
        if !dec.is_a(index as usize, "NiFlipController") {
            return None;
        }
        let s = dec.get(index)?;
        let sources: Vec<_> = s
            .refs("sources")?
            .iter()
            .map(|&r| Some(dec.get(r)?.text("file_name")?.to_owned()))
            .collect();
        if sources.is_empty() {
            return None;
        }
        let start = s.float("start_time").unwrap_or_default();
        let duration = s.float("stop_time").unwrap_or(start) - start;
        let delta = s.float("delta").unwrap_or(duration / sources.len() as f32);
        let track = s
            .block_ref("interpolator")
            .filter(|&i| dec.is_a(i as usize, "NiFloatInterpolator"))
            .and_then(|i| value_track(dec, i, "NiFloatInterpolator"));
        Some(Self {
            slot: s.int("texture_slot")?,
            sources,
            frequency: s.float("frequency").unwrap_or(1.),
            phase: s.float("phase").unwrap_or_default(),
            start,
            duration,
            delta,
            track,
        })
    }

    pub fn frame(&self, seconds: f32) -> usize {
        let elapsed = seconds * self.frequency + self.phase;
        let t = if self.duration.is_finite() && self.duration > 0. {
            elapsed.rem_euclid(self.duration)
        } else {
            elapsed
        };
        if let Some(v) = self
            .track
            .as_ref()
            .and_then(|track| track.at(self.start + t))
        {
            return (v[0] as usize).min(self.sources.len() - 1);
        }
        if self.delta > 0. {
            (t / self.delta)
                .floor()
                .rem_euclid(self.sources.len() as f32) as usize
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Struct, Value::*};
    #[test]
    fn flip_delta_and_interpolator() {
        let mut d = Decoded {
            lineage: vec![
                vec!["NiFlipController".into()],
                vec!["NiFloatInterpolator".into()],
            ],
            blocks: vec![
                Ok(Struct {
                    fields: vec![
                        ("sources".into(), RefList(vec![2, -1])),
                        ("texture_slot".into(), Int(4)),
                        ("frequency".into(), Float(2.)),
                        ("delta".into(), Float(0.5)),
                    ],
                }),
                Ok(Struct {
                    fields: vec![("value".into(), Float(1.))],
                }),
                Ok(Struct {
                    fields: vec![(
                        "file_name".into(),
                        Str {
                            index: None,
                            text: Some("fire.dds".into()),
                        },
                    )],
                }),
            ],
        };
        let c = FlipController::read(&d, 0).unwrap();
        assert_eq!(c.slot, 4);
        assert_eq!(c.sources, [Some("fire.dds".into()), None]);
        assert_eq!([0., 0.25, 0.5].map(|t| c.frame(t)), [0, 1, 0]);
        d.blocks[0]
            .as_mut()
            .unwrap()
            .fields
            .push(("interpolator".into(), Ref(1)));
        assert_eq!(FlipController::read(&d, 0).unwrap().frame(0.), 1);
    }
}
