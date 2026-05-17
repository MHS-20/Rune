use std::collections::BTreeMap;

pub fn sort_keys(map: BTreeMap<String, String>) -> BTreeMap<String, String> {
    map.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sort_keys() {
        let mut map = BTreeMap::new();
        map.insert("zebra".to_string(), "1".to_string());
        map.insert("apple".to_string(), "2".to_string());
        map.insert("mango".to_string(), "3".to_string());

        let sorted = sort_keys(map);
        let keys: Vec<&str> = sorted.keys().map(|s| s.as_str()).collect();
        assert_eq!(keys, vec!["apple", "mango", "zebra"]);
    }
}
