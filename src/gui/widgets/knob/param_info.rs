use std::any::TypeId;

use truce::params::{ParamInfo, Params};

/// Reads parameter metadata from a per-context cache.
///
/// `Params::param_infos()` allocates and copies the full metadata vector on
/// every call, so widgets must never call it directly per frame.
pub fn cached_param_info<P: Params + ?Sized>(
    context: &egui::Context,
    params: &P,
    id: u32,
) -> Option<ParamInfo> {
    cached_param_info_with(context, TypeId::of::<P>(), id, || params.param_infos())
}

fn cached_param_info_with(
    context: &egui::Context,
    type_id: TypeId,
    id: u32,
    load: impl FnOnce() -> Vec<ParamInfo>,
) -> Option<ParamInfo> {
    let key = egui::Id::new(("orbit-fm:param-info", type_id, id));
    if let Some(info) = context.data(|data| data.get_temp::<ParamInfo>(key)) {
        return Some(info);
    }
    let info = load().into_iter().find(|info| info.id == id)?;
    context.data_mut(|data| data.insert_temp(key, info));
    Some(info)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use truce::params::{ParamFlags, ParamRange, ParamUnit, ParamValueKind};

    use super::*;

    fn info(id: u32, default_plain: f64) -> ParamInfo {
        ParamInfo {
            id,
            name: "test",
            short_name: "t",
            group: "",
            range: ParamRange::Linear {
                min: 0.0,
                max: 10.0,
            },
            default_plain,
            flags: ParamFlags::AUTOMATABLE,
            unit: ParamUnit::None,
            kind: ParamValueKind::Float,
            midi_map: None,
            midi_channel: None,
        }
    }

    #[test]
    fn caches_each_type_and_parameter_pair_and_loads_once() {
        let context = egui::Context::default();
        let loads = Cell::new(0);
        let load = |id, default_plain| {
            loads.set(loads.get() + 1);
            vec![info(id, default_plain)]
        };

        for _ in 0..10 {
            let found =
                cached_param_info_with(&context, TypeId::of::<u32>(), 7, || load(7, 1.5)).unwrap();
            assert_eq!(found.id, 7);
            assert_eq!(found.default_plain, 1.5);
        }
        assert_eq!(loads.get(), 1);

        let other_type =
            cached_param_info_with(&context, TypeId::of::<u64>(), 7, || load(7, 9.0)).unwrap();
        assert_eq!(other_type.default_plain, 9.0);
        assert_eq!(loads.get(), 2);

        let other_id =
            cached_param_info_with(&context, TypeId::of::<u32>(), 8, || load(8, 0.0)).unwrap();
        assert_eq!(other_id.id, 8);
        assert_eq!(loads.get(), 3);
    }

    #[test]
    fn returns_none_for_missing_parameter() {
        let context = egui::Context::default();
        let found =
            cached_param_info_with(&context, TypeId::of::<u32>(), 99, || vec![info(1, 0.0)]);
        assert!(found.is_none());
    }
}
