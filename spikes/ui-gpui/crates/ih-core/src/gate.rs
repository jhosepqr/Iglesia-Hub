//! Invariante: un incremento de versión = un evento de `broadcast`.
#![forbid(unsafe_code)]

/// Qué hacer con un evento que acaba de llegar.
#[derive(Debug, PartialEq, Eq)]
pub enum Gate {
    /// La versión es exactamente la siguiente. Hay que aplicarlo.
    Apply,
    /// Ya está cubierto por el snapshot, o todavía no hay snapshot.
    Ignore,
    /// Falta al menos un número. Hay que tirar el estado derivado y pedir snapshot.
    Gap,
}

/// Versión del último estado que la UI ya aplicó.
#[derive(Debug, Default)]
pub struct VersionGate {
    last: u64,
    live: bool,
}

impl VersionGate {
    pub fn last(&self) -> u64 {
        self.last
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    /// El snapshot manda. A partir de acá solo cuentan versiones mayores.
    pub fn on_snapshot(&mut self, version: u64) {
        self.last = version;
        self.live = true;
    }

    /// `Lagged`: el estado derivado ya no sirve hasta el próximo snapshot.
    pub fn on_lag(&mut self) {
        self.live = false;
    }

    pub fn on_event(&mut self, version: u64) -> Gate {
        if !self.live || version <= self.last {
            return Gate::Ignore;
        }
        if version != self.last + 1 {
            self.live = false;
            return Gate::Gap;
        }
        self.last = version;
        Gate::Apply
    }
}

/// Ordena hechos que llegaron antes que el `oneshot` del snapshot y descarta
/// los que el snapshot ya incluye. Si hay un hueco, devuelve error.
pub fn versions_after_snapshot(snapshot: u64, buffered: &[u64]) -> Result<Vec<u64>, ()> {
    let mut versions: Vec<u64> = buffered
        .iter()
        .copied()
        .filter(|version| *version > snapshot)
        .collect();
    versions.sort_unstable();
    versions.dedup();
    let mut gate = VersionGate::default();
    gate.on_snapshot(snapshot);
    let mut applied = Vec::new();
    for version in versions {
        match gate.on_event(version) {
            Gate::Apply => applied.push(version),
            Gate::Ignore => {}
            Gate::Gap => return Err(()),
        }
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::{Gate, VersionGate, versions_after_snapshot};

    #[test]
    fn snapshot_then_contiguous_events() {
        let mut gate = VersionGate::default();
        gate.on_snapshot(5);
        assert_eq!(gate.on_event(5), Gate::Ignore);
        assert_eq!(gate.on_event(6), Gate::Apply);
        assert_eq!(gate.on_event(7), Gate::Apply);
        assert_eq!(gate.last(), 7);
    }

    #[test]
    fn gap_drops_the_live_flag() {
        let mut gate = VersionGate::default();
        gate.on_snapshot(2);
        assert_eq!(gate.on_event(4), Gate::Gap);
        assert!(!gate.is_live());
        assert_eq!(gate.on_event(5), Gate::Ignore);
    }

    #[test]
    fn events_that_won_the_race_with_the_snapshot_are_applied_in_order() {
        let applied = versions_after_snapshot(5, &[6, 4, 7, 6]).expect("contiguo");
        assert_eq!(applied, vec![6, 7]);
    }

    #[test]
    fn a_hole_after_the_snapshot_asks_for_another() {
        assert!(versions_after_snapshot(5, &[7]).is_err());
    }
}
