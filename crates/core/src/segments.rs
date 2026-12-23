//! Lista CSV del muxer `segment` de FFmpeg (`archivo,inicio,fin` por línea).

/// Últimos segmentos completos que cubren `seconds`, del más antiguo al más nuevo.
pub fn covering(csv: &str, seconds: f64) -> Vec<String> {
    let all: Vec<(&str, f64, f64)> = csv
        .lines()
        .filter_map(|line| {
            let mut fields = line.rsplitn(3, ',');
            let end = fields.next()?.trim().parse().ok()?;
            let start = fields.next()?.parse().ok()?;
            Some((fields.next()?, start, end))
        })
        .collect();
    let Some(&(_, _, last_end)) = all.last() else {
        return Vec::new();
    };
    // El margen evita añadir un segmento entero por errores de redondeo.
    let from = last_end - seconds + 0.05;
    all.into_iter()
        .filter(|&(_, _, end)| end > from)
        .map(|(name, ..)| name.to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_needed_tail() {
        let csv = "a.ts,0.000000,1.000000\nb.ts,1.000000,2.000000\nc.ts,2.000000,3.016667\n";
        assert_eq!(covering(csv, 2.0), ["b.ts", "c.ts"]);
        assert_eq!(covering(csv, 60.0), ["a.ts", "b.ts", "c.ts"]);
        assert!(covering("", 30.0).is_empty());
        assert!(covering("a.ts,0.0", 30.0).is_empty());
    }
}
