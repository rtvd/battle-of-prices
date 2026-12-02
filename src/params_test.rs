use super::*;               // xxx's (even private) items

#[test]
fn parse_negative() {
    assert_eq!(
        ConstantOrRange::from_str("-20.3"),
        Ok(ConstantOrRange::Constant { value: -20.3 })
    );
}

#[test]
fn parse_zero() {
    assert_eq!(
        ConstantOrRange::from_str("0"),
        Ok(ConstantOrRange::Constant { value: 0.0 })
    );
}

#[test]
fn parse_positive() {
    assert_eq!(
        ConstantOrRange::from_str("123"),
        Ok(ConstantOrRange::Constant { value: 123.0 })
    );
}

#[test]
fn parse_range() {
    assert_eq!(
        ConstantOrRange::from_str("0.1..0.5"),
        Ok(ConstantOrRange::Range { from: 0.1, upto: 0.5 })
    );
}
