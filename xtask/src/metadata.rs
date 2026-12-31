/// A workspace package and its integration test targets (`tests/*.rs`).
#[derive(Debug, PartialEq, Eq)]
pub struct Package<'a> {
    pub name: &'a str,
    pub tests: Vec<&'a str>,
}

// Cargo metadata --no-deps lists only workspace packages. Read just the
// fields needed here, ignoring the rest of the JSON document.
pub fn packages(json: &str) -> Option<Vec<Package<'_>>> {
    let packages = items(field(json, "packages")?)?
        .into_iter()
        .map(|package| {
            let mut tests = Vec::new();
            for target in items(field(package, "targets")?)? {
                if items(field(target, "kind")?)?.contains(&"\"test\"") {
                    tests.push(string(field(target, "name")?)?);
                }
            }
            Some(Package {
                name: string(field(package, "name")?)?,
                tests,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (!packages.is_empty()).then_some(packages)
}

/// The raw values of a JSON array.
fn items(array: &str) -> Option<Vec<&str>> {
    let mut array = array.strip_prefix('[')?.strip_suffix(']')?.trim();
    let mut values = Vec::new();
    while !array.is_empty() {
        let (value, rest) = take_value(array)?;
        values.push(value);
        let rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        array = rest.strip_prefix(',')?.trim_start();
        if array.is_empty() {
            return None;
        }
    }
    Some(values)
}

fn string(value: &str) -> Option<&str> {
    value.strip_prefix('"')?.strip_suffix('"')
}

fn field<'a>(object: &'a str, field_name: &str) -> Option<&'a str> {
    let mut fields = object.trim_start().strip_prefix('{')?;
    loop {
        let (key, rest) = take_string(fields.trim_start())?;
        let rest = rest.trim_start().strip_prefix(':')?;
        let (value, rest) = take_value(rest.trim_start())?;
        if key.strip_prefix('"')?.strip_suffix('"')? == field_name {
            return Some(value);
        }
        fields = rest.trim_start().strip_prefix(',')?;
    }
}

fn take_string(input: &str) -> Option<(&str, &str)> {
    let mut bytes = input.strip_prefix('"')?.bytes().enumerate();
    while let Some((index, byte)) = bytes.next() {
        match byte {
            b'"' => return Some(input.split_at(index + 2)),
            b'\\' => {
                bytes.next()?;
            }
            _ => {}
        }
    }
    None
}

fn take_value(input: &str) -> Option<(&str, &str)> {
    match input.as_bytes().first()? {
        b'"' => take_string(input),
        b'{' | b'[' => {
            let mut rest = input;
            let mut depth = 0;
            while let Some(first) = rest.as_bytes().first() {
                match first {
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(input.split_at(input.len() - rest.len() + 1));
                        }
                    }
                    b'"' => {
                        rest = take_string(rest)?.1;
                        continue;
                    }
                    _ => {}
                }
                rest = &rest[rest.chars().next()?.len_utf8()..];
            }
            None
        }
        _ => {
            let end = input.find([',', '}', ']']).unwrap_or(input.len());
            (end != 0).then(|| input.split_at(end))
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    proptest! {
        /// Rendered metadata reads back as the same packages and `test`
        /// targets, whatever else the document holds.
        #[test]
        fn rendered_metadata_reads_back(
            packages in vec(
                ("[a-z][a-z0-9_-]{0,8}", vec(
                    (select(&["lib", "bin", "test", "bench", "example"][..]), "[a-z][a-z0-9_]{0,8}"),
                    0..5,
                )),
                1..5,
            ),
            // Structural characters inside a string must not end a value.
            noise in "[ -~]{0,12}",
            space in "[ \n]{0,2}",
        ) {
            let noise = noise.replace('\\', "\\\\").replace('"', "\\\"");
            let comma = format!("{space},{space}");
            let render = |(name, targets): &(String, Vec<(&str, String)>)| {
                let targets = targets
                    .iter()
                    .map(|(kind, name)| {
                        format!(r#"{{"doc":"{noise}","kind":["{kind}"],"name":"{name}"}}"#)
                    })
                    .collect::<Vec<_>>()
                    .join(&comma);
                format!(r#"{{"about":"{noise}","targets":[{space}{targets}{space}],"name":"{name}"}}"#)
            };
            let rendered = packages.iter().map(render).collect::<Vec<_>>().join(&comma);
            let json = format!(r#"{{"x":["{noise}",1],"packages":[{rendered}{space}],"version":1}}"#);
            let expected = packages
                .iter()
                .map(|(name, targets)| Package {
                    name,
                    tests: targets
                        .iter()
                        .filter(|(kind, _)| *kind == "test")
                        .map(|(_, name)| name.as_str())
                        .collect(),
                })
                .collect::<Vec<_>>();
            prop_assert_eq!(super::packages(&json), Some(expected));
        }
    }

    #[test]
    fn reads_package_names_and_only_their_integration_tests() {
        let json = r#"{"packages":[
            {"name":"a","dependencies":[{"name":"x"}],"targets":[
                {"kind":["lib"],"name":"a"},
                {"kind":["test"],"name":"laws"},
                {"kind":["bench"],"name":"speed"}]},
            {"name":"b","targets":[]}],"version":1}"#;
        let package = |name, tests| Package { name, tests };
        assert_eq!(
            packages(json),
            Some(vec![package("a", vec!["laws"]), package("b", vec![])])
        );
        assert_eq!(packages(r#"{"packages":[]}"#), None);
        assert_eq!(packages(r#"{"packages":[{"name":"a"}]}"#), None);
    }
}
