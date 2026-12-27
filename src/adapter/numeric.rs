//! PostgreSQL's binary `NUMERIC`, shared by the SQLx and Diesel adapters.

/// Renders a binary `NUMERIC` as the server would: a header of digit count,
/// weight, sign and scale, followed by base-10000 digits.
pub(crate) fn numeric_text(bytes: &[u8]) -> Result<String, String> {
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect();

    let [count, weight, sign, scale, digits @ ..] = words.as_slice() else {
        return Err("truncated NUMERIC value".to_owned());
    };

    let mut text = match *sign {
        0x0000 => String::new(),
        0x4000 => "-".to_owned(),
        0xC000 => return Ok("NaN".to_owned()),
        0xD000 => return Ok("Infinity".to_owned()),
        0xF000 => return Ok("-Infinity".to_owned()),
        other => {
            return Err(format!("NUMERIC sign {other:#x}"));
        }
    };

    let weight = i32::from(weight.cast_signed());

    let digit = |position: i32| {
        usize::try_from(position)
            .ok()
            .filter(|&index| index < usize::from(*count))
            .and_then(|index| digits.get(index))
            .copied()
            .unwrap_or(0)
    };

    if weight < 0 {
        text.push('0');
    } else {
        text.push_str(&digit(0).to_string());
        for position in 1..=weight {
            text.push_str(&format!("{:04}", digit(position)));
        }
    }

    let scale = usize::from(*scale);

    if scale > 0 {
        let mut fraction = String::with_capacity(scale + 3);
        let mut position = weight + 1;
        while fraction.len() < scale {
            fraction.push_str(&format!("{:04}", digit(position)));
            position += 1;
        }
        fraction.truncate(scale);
        text.push('.');
        text.push_str(&fraction);
    }

    Ok(text)
}
