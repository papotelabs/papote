use super::*;

fn iface(name: &str, addrs: &[[u8; 4]]) -> Iface {
    Iface {
        name: name.into(),
        addrs: addrs.iter().map(|a| Ipv4Addr::from(*a)).collect(),
    }
}

fn lan(address: [u8; 4], interface: Option<&str>) -> Option<Lan> {
    Some(Lan {
        address: address.into(),
        interface: interface.map(str::to_owned),
    })
}

fn several() -> Vec<Iface> {
    vec![
        iface("Wi-Fi", &[[192, 168, 1, 20]]),
        iface("Ethernet", &[[169, 254, 3, 4], [10, 0, 0, 5]]),
        iface("Loopback", &[[127, 0, 0, 1]]),
    ]
}

#[test]
fn the_default_routes_address_wins() {
    let route = Some(Ipv4Addr::new(192, 168, 1, 20));
    assert_eq!(
        choose(&several(), route),
        lan([192, 168, 1, 20], Some("Wi-Fi"))
    );
}

#[test]
fn without_a_default_route_the_first_suitable_by_name() {
    assert_eq!(
        choose(&several(), None),
        lan([10, 0, 0, 5], Some("Ethernet"))
    );
}

#[test]
fn an_unsuitable_route_address_falls_back() {
    let route = Some(Ipv4Addr::LOCALHOST);
    assert_eq!(
        choose(&several(), route),
        lan([10, 0, 0, 5], Some("Ethernet"))
    );
    let route = Some(Ipv4Addr::UNSPECIFIED);
    assert_eq!(
        choose(&several(), route),
        lan([10, 0, 0, 5], Some("Ethernet"))
    );
}

#[test]
fn a_route_on_an_unlisted_interface_has_no_name() {
    let route = Some(Ipv4Addr::new(10, 8, 0, 2));
    assert_eq!(choose(&several(), route), lan([10, 8, 0, 2], None));
}

#[test]
fn loopback_and_link_local_only_is_none() {
    let only = vec![
        iface("lo", &[[127, 0, 0, 1]]),
        iface("eth0", &[[169, 254, 9, 9]]),
        iface("down", &[]),
    ];
    assert_eq!(choose(&only, None), None);
    assert_eq!(choose(&[], None), None);
}

#[test]
fn the_report_has_the_view_shape() {
    assert_eq!(
        report(lan([192, 168, 1, 20], Some("Wi-Fi")).as_ref()),
        json!({ "address": "192.168.1.20", "interface": "Wi-Fi" })
    );
    assert_eq!(
        report(lan([10, 8, 0, 2], None).as_ref()),
        json!({ "address": "10.8.0.2", "interface": null })
    );
    assert_eq!(report(None), Value::Null);
}
