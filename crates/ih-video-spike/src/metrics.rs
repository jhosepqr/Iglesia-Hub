//! Percentiles de las muestras de tiempo. El método es rango más cercano.

/// `pct` va de 0 a 1. Ordena `samples`. Vacío devuelve `None`.
pub fn percentile(samples: &mut [u64], pct: f64) -> Option<u64> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    let last = samples.len() - 1;
    let rank = (last as f64 * pct).round();
    let index = usize::try_from(rank as u64).unwrap_or(last).min(last);
    samples.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::percentile;

    #[test]
    fn p50_y_p95_del_ejemplo() {
        let mut samples = [10, 20, 30, 40, 100];
        assert_eq!(percentile(&mut samples.clone(), 0.50), Some(30));
        assert_eq!(percentile(&mut samples, 0.95), Some(100));
    }

    #[test]
    fn vacio_no_inventa_un_numero() {
        assert_eq!(percentile(&mut [], 0.50), None);
    }
}
