//! The fields of a logical router that the vendor's specification has, for [`Sent`](crate::shared::sent::Sent). A
//! service that drops an unknown field without an error would else lose a part of the routing.

/// By the end of the path to them, as short as it can be: a name with the same fields in every place is alone, and any
/// other has as many of the names around it as tell the places apart. An empty list is for what has no fields there,
/// such as `deny` or the name of a profile. An OSPFv3 area, `ah` and `rp` of `pim6` are open in the specification, which
/// says that they are like an OSPF area, like `esp.authentication` and like `rp` of `pim`.
#[rustfmt::skip]
pub(super) const INSIDE: &[(&str, &[&str])] = &[
    ("vrf", &[
        "name", "interface", "global_vrid", "zone_name", "sdwan_type", "failure_condition", "ping_count",
        "ping_interval", "admin_dists", "vr_admin_dists", "rib_filter", "bgp", "routing_table", "ospf", "ospfv3",
        "ecmp", "multicast", "rip", "destination_ip_group"
    ]),
    ("vrf.interface", &[]),
    ("local_address.interface", &[]),
    ("static_route.interface", &[]),
    ("area.interface", &[
        "name", "enable", "mtu_ignore", "passive", "priority", "link_type", "metric", "authentication", "bfd", "timing",
        "vr_timing"
    ]),
    ("weighted_round_robin.interface", &["name", "weight"]),
    ("static_route6.interface", &[]),
    ("pim.interface", &["name", "description", "dr_priority", "send_bsm", "if_timer", "neighbor_filter"]),
    ("static_rp.interface", &[]),
    ("candidate_rp.interface", &[]),
    ("pim6.interface", &["name", "description", "dr_priority", "send_bsm", "if_timer", "neighbor_filter"]),
    ("dynamic.interface", &[
        "name", "version", "robustness", "group_filter", "max_groups", "max_sources", "query_profile",
        "router_alert_policing"
    ]),
    ("static.interface", &[]),
    ("originator_id.interface", &[]),
    ("interface_group.interface", &[]),
    ("rip.interface", &[
        "name", "enable", "mode", "split_horizon", "authentication", "bfd", "interface_inbound_distribute_list",
        "interface_outbound_distribute_list"
    ]),
    ("admin_dists", &[
        "static", "static_ipv6", "ospf_inter", "ospf_intra", "ospf_ext", "ospfv3_inter", "ospfv3_intra", "ospfv3_ext",
        "bgp_internal", "bgp_external", "bgp_local", "rip"
    ]),
    ("admin_dists.static", &[]),
    ("vr_admin_dists.static", &[]),
    ("ipv4.static", &["route_map"]),
    ("ipv6.static", &["route_map"]),
    ("igmp.static", &["name", "interface", "group_address", "source_address"]),
    ("mld.static", &["name", "interface", "group_address", "source_address"]),
    ("admin_dists.rip", &[]),
    ("vr_admin_dists.rip", &[]),
    ("ipv4.rip", &["route_map"]),
    ("ipv6.rip", &["route_map"]),
    ("vrf.rip", &[
        "enable", "default_information_originate", "global_timer", "auth_profile", "redistribution_profile",
        "global_bfd", "global_inbound_distribute_list", "global_outbound_distribute_list", "interface"
    ]),
    ("vr_admin_dists", &[
        "static", "static_ipv6", "ospf_int", "ospf_ext", "ospfv3_int", "ospfv3_ext", "ibgp", "ebgp", "rip"
    ]),
    ("vr_admin_dists.ibgp", &[]),
    ("type.ibgp", &["import_nexthop", "export_nexthop", "remove_private_as"]),
    ("vr_admin_dists.ebgp", &[]),
    ("type.ebgp", &["import_nexthop", "export_nexthop", "remove_private_as"]),
    ("rib_filter", &["ipv4", "ipv6"]),
    ("rib_filter.ipv4", &["static", "bgp", "ospf", "rip"]),
    ("address_family.ipv4", &[]),
    ("filtering_profile.ipv4", &[]),
    ("type.ipv4", &["summary_prefix", "suppress_map", "attribute_map"]),
    ("redistribution_profile.ipv4", &["unicast"]),
    ("advertise_network.ipv4", &["network"]),
    ("ipv4.bgp", &["route_map"]),
    ("ipv6.bgp", &["route_map"]),
    ("vrf.bgp", &[
        "enable", "router_id", "local_as", "confederation_member_as", "install_route", "enforce_first_as",
        "fast_external_failover", "ecmp_multi_as", "default_local_preference", "graceful_shutdown",
        "always_advertise_network_route", "reject_default_route", "allow_redist_default_route", "as_format", "med",
        "aggregate", "graceful_restart", "global_bfd", "peer_group", "aggregate_routes", "redistribution_profile",
        "advertise_network", "policy", "redist_rules"
    ]),
    ("ipv4.ospf", &["route_map"]),
    ("ipv6.ospf", &["route_map"]),
    ("vrf.ospf", &[
        "router_id", "enable", "rfc1583", "reject_default_route", "allow_redist_default_route", "flood_prevention",
        "spf_timer", "global_if_timer", "vr_timers", "global_bfd", "auth_profile", "redistribution_profile", "area",
        "export_rules", "graceful_restart"
    ]),
    ("rib_filter.ipv6", &["static", "bgp", "ospf", "rip"]),
    ("address_family.ipv6", &[]),
    ("filtering_profile.ipv6", &[]),
    ("type.ipv6", &["summary_prefix", "suppress_map", "attribute_map"]),
    ("redistribution_profile.ipv6", &["unicast"]),
    ("advertise_network.ipv6", &["network"]),
    ("routing_table.ipv6", &["static_route"]),
    ("bgp.med", &["always_compare_med", "deterministic_med_comparison"]),
    ("match.med", &[]),
    ("update.med", &[]),
    ("aggregate_route_attributes.med", &[]),
    ("aggregate", &["aggregate_med"]),
    ("bgp.graceful_restart", &["enable", "stale_route_time", "max_peer_restart_time", "local_restart_time"]),
    ("ospf.graceful_restart", &[
        "enable", "grace_period", "helper_enable", "strict_LSA_checking", "max_neighbor_restart_time"
    ]),
    ("ospfv3.graceful_restart", &[
        "enable", "grace_period", "helper_enable", "strict_LSA_checking", "max_neighbor_restart_time"
    ]),
    ("global_bfd", &["profile"]),
    ("peer_group", &[
        "name", "enable", "aggregated_confed_as_path", "soft_reset_with_stored_info", "type", "address_family",
        "filtering_profile", "connection_options", "peer"
    ]),
    ("peer_group.type", &["ibgp", "ebgp", "ibgp_confed", "ebgp_confed"]),
    ("aggregate_routes.type", &["ipv4", "ipv6"]),
    ("area.type", &["normal", "stub", "nssa"]),
    ("advertise.type", &[]),
    ("ibgp_confed", &["import_nexthop", "export_nexthop"]),
    ("ebgp_confed", &["import_nexthop", "export_nexthop"]),
    ("address_family", &["ipv4", "ipv6"]),
    ("filtering_profile", &["ipv4", "ipv6"]),
    ("peer_group.connection_options", &["timers", "multihop", "authentication", "dampening", "local_as", "mode"]),
    ("peer.connection_options", &[
        "keep_alive_interval", "hold_time", "idle_hold_time", "min_route_adv_interval", "multihop", "open_delay_time",
        "incoming_bgp_connection", "outgoing_bgp_connection", "max_prefixes", "timers", "authentication", "dampening",
        "local_as", "mode"
    ]),
    ("connection_options.multihop", &[]),
    ("bfd.multihop", &["min_received_ttl"]),
    ("connection_options.authentication", &[]),
    ("area.authentication", &[]),
    ("interface.authentication", &[]),
    ("virtual_link.authentication", &[]),
    ("esp.authentication", &["sha1", "sha256", "sha384", "sha512", "md5", "none"]),
    ("peer.authentication", &[]),
    ("peer_group.peer", &[
        "name", "enable", "passive", "peer_as", "peering_type", "reflector_client",
        "subsequent_address_family_identifier", "enable_sender_side_loop_detection", "enable_mp_bgp", "inherit",
        "local_address", "peer_address", "max_prefixes", "connection_options", "bfd"
    ]),
    ("msdp.peer", &[
        "name", "enable", "local_address", "peer_as", "peer_address", "authentication", "max_sa", "inbound_sa_filter",
        "outbound_sa_filter"
    ]),
    ("passive", &[]),
    ("subsequent_address_family_identifier", &["unicast", "multicast"]),
    ("unicast", &[]),
    ("subsequent_address_family_identifier.multicast", &[]),
    ("network.multicast", &[]),
    ("route_table.multicast", &[]),
    ("vrf.multicast", &[
        "enable", "enable_v6", "mode", "route_ageout_time", "static_route", "static_route6", "pim", "pim6", "igmp",
        "mld", "msdp", "interface_group", "ssm_address_space", "spt_threshold", "rp"
    ]),
    ("inherit", &["yes", "no"]),
    ("yes", &[]),
    ("no", &["address_family", "filtering_profile"]),
    ("local_address", &["interface", "ip"]),
    ("local_address.ip", &[]),
    ("peer_address.ip", &[]),
    ("routing_table.ip", &["static_route"]),
    ("originator_id.ip", &[]),
    ("peer_address", &["ip", "fqdn"]),
    ("incoming_bgp_connection", &["remote_port", "allow"]),
    ("incoming_bgp_connection.allow", &[]),
    ("outgoing_bgp_connection.allow", &[]),
    ("import.rules.action.allow", &["dampening", "update"]),
    ("export.rules.action.allow", &["update"]),
    ("outgoing_bgp_connection", &["local_port", "allow"]),
    ("peer.bfd", &["profile", "multihop"]),
    ("static_route.bfd", &["profile"]),
    ("interface.bfd", &["profile"]),
    ("virtual_link.bfd", &["profile"]),
    ("aggregate_routes", &["name", "description", "enable", "summary_only", "as_set", "same_med", "type"]),
    ("bgp.redistribution_profile", &["ipv4", "ipv6"]),
    ("ospf.redistribution_profile", &[]),
    ("ospfv3.redistribution_profile", &[]),
    ("rip.redistribution_profile", &[]),
    ("advertise_network", &["ipv4", "ipv6"]),
    ("network", &["name", "unicast", "multicast", "backdoor"]),
    ("bgp.policy", &["import", "export", "conditional_advertisement", "aggregation"]),
    ("conditional_advertisement.policy", &["name", "enable", "used_by", "non_exist_filters", "advertise_filters"]),
    ("import", &["rules"]),
    ("rules", &["name", "enable", "used_by", "match", "action"]),
    ("match", &[
        "afi", "safi", "route_table", "address_prefix", "nexthop", "from_peer", "med", "as_path", "community",
        "extended_community"
    ]),
    ("match.route_table", &[]),
    ("redist_rules.route_table", &[]),
    ("static_route.route_table", &["unicast", "multicast", "both", "no_install"]),
    ("address_prefix", &["name", "exact"]),
    ("match.nexthop", &[]),
    ("update.nexthop", &[]),
    ("aggregate_route_attributes.nexthop", &[]),
    ("ip.static_route.nexthop", &[
        "receive", "discard", "ip_address", "ipv6_address", "fqdn", "next_lr", "next_vr", "tunnel"
    ]),
    ("ipv6.static_route.nexthop", &[
        "receive", "discard", "ip_address", "ipv6_address", "fqdn", "next_lr", "next_vr", "tunnel"
    ]),
    ("multicast.static_route.nexthop", &["ip_address"]),
    ("static_route6.nexthop", &["ip_address"]),
    ("match.as_path", &["regex"]),
    ("update.as_path", &["none", "remove", "prepend", "remove_and_prepend"]),
    ("aggregate_route_attributes.as_path", &["none", "remove", "prepend", "remove_and_prepend"]),
    ("match.community", &["regex"]),
    ("update.community", &["none", "remove_all", "remove_regex", "append", "overwrite"]),
    ("aggregate_route_attributes.community", &["none", "remove_all", "remove_regex", "append", "overwrite"]),
    ("match.extended_community", &["regex"]),
    ("update.extended_community", &["none", "remove_all", "remove_regex", "append", "overwrite"]),
    ("aggregate_route_attributes.extended_community", &["none", "remove_all", "remove_regex", "append", "overwrite"]),
    ("action", &["deny", "allow"]),
    ("deny", &[]),
    ("import.rules.action.allow.update", &[
        "local_preference", "med", "weight", "nexthop", "origin", "as_path_limit", "as_path", "community",
        "extended_community"
    ]),
    ("export.rules.action.allow.update", &[
        "local_preference", "med", "nexthop", "origin", "as_path_limit", "as_path", "community", "extended_community"
    ]),
    ("none", &[]),
    ("remove", &[]),
    ("remove_all", &[]),
    ("export", &["rules"]),
    ("conditional_advertisement", &["policy"]),
    ("non_exist_filters", &["name", "enable", "match"]),
    ("advertise_filters", &["name", "enable", "match"]),
    ("aggregation", &["address"]),
    ("aggregation.address", &[
        "name", "prefix", "enable", "summary", "as_set", "aggregate_route_attributes", "suppress_filters",
        "advertise_filters"
    ]),
    ("static_rp.address", &[]),
    ("candidate_rp.address", &[]),
    ("aggregate_route_attributes", &[
        "local_preference", "med", "weight", "nexthop", "origin", "as_path_limit", "as_path", "community",
        "extended_community"
    ]),
    ("suppress_filters", &["name", "enable", "match"]),
    ("redist_rules", &[
        "name", "address_family_identifier", "route_table", "enable", "set_origin", "set_med", "set_local_preference",
        "set_as_path_limit", "set_community", "set_extended_community", "metric"
    ]),
    ("routing_table", &["ip", "ipv6"]),
    ("ip.static_route", &[
        "name", "destination", "interface", "nexthop", "admin_dist", "metric", "option", "route_table", "bfd",
        "path_monitor", "tag", "allow_loopback_src"
    ]),
    ("ipv6.static_route", &[
        "name", "destination", "interface", "nexthop", "admin_dist", "metric", "option", "route_table", "bfd",
        "path_monitor", "tag", "allow_loopback_src"
    ]),
    ("multicast.static_route", &["name", "destination", "interface", "nexthop", "preference"]),
    ("receive", &[]),
    ("discard", &[]),
    ("option", &["passive"]),
    ("both", &[]),
    ("no_install", &[]),
    ("path_monitor", &["enable", "failure_condition", "hold_time", "monitor_destinations"]),
    ("monitor_destinations", &[
        "name", "enable", "source", "source_override", "destination", "destination_fqdn", "interval", "count"
    ]),
    ("flood_prevention", &["hello", "lsa"]),
    ("hello", &["enable", "max_packet"]),
    ("lsa", &["enable", "max_packet"]),
    ("vr_timers", &["spf_calculation_delay", "lsa_interval"]),
    ("ospf.auth_profile", &["name", "password", "md5"]),
    ("ospfv3.auth_profile", &["name", "spi", "esp", "ah"]),
    ("rip.auth_profile", &[]),
    ("auth_profile.md5", &["name", "key", "preferred"]),
    ("authentication.md5", &["key"]),
    ("ah.md5", &["key"]),
    ("area", &["name", "authentication", "type", "range", "vr_range", "interface", "virtual_link"]),
    ("normal", &["abr"]),
    ("abr", &["import_list", "export_list", "inbound_filter_list", "outbound_filter_list"]),
    ("stub", &["no_summary", "accept_summary", "default_route_metric", "default_route", "abr"]),
    ("default_route", &["disable", "advertise"]),
    ("disable", &[]),
    ("default_route.advertise", &["metric", "type"]),
    ("nssa_ext_range.advertise", &[]),
    ("range.advertise", &[]),
    ("vr_range.advertise", &[]),
    ("nssa", &["no_summary", "accept_summary", "default_information_originate", "nssa_ext_range", "abr"]),
    ("nssa.default_information_originate", &["metric", "metric_type"]),
    ("rip.default_information_originate", &[]),
    ("nssa_ext_range", &["name", "advertise", "suppress"]),
    ("suppress", &[]),
    ("range", &["name", "substitute", "advertise"]),
    ("vr_range", &["name", "advertise", "suppress"]),
    ("link_type", &["broadcast", "p2p", "p2mp"]),
    ("broadcast", &[]),
    ("p2p", &[]),
    ("p2mp", &["neighbor"]),
    ("neighbor", &["name", "priority"]),
    ("interface.vr_timing", &["hello_interval", "dead_counts", "retransmit_interval", "transit_delay", "gr_delay"]),
    ("virtual_link.vr_timing", &["hello_interval", "dead_counts", "retransmit_interval", "transit_delay"]),
    ("virtual_link", &[
        "name", "neighbor_id", "transit_area_id", "enable", "instance_id", "timing", "vr_timing", "authentication",
        "bfd"
    ]),
    ("export_rules", &["name", "new_path_type", "new_tag", "metric"]),
    ("ospfv3", &[
        "enable", "reject_default_route", "allow_redist_default_route", "router_id", "global_bfd",
        "disable_transit_traffic", "vr_timers", "auth_profile", "spf_timer", "global_if_timer",
        "redistribution_profile", "area", "export_rules", "graceful_restart"
    ]),
    ("esp", &["authentication", "encryption"]),
    ("sha1", &["key"]),
    ("sha256", &["key"]),
    ("sha384", &["key"]),
    ("sha512", &["key"]),
    ("encryption", &["algorithm", "key"]),
    ("encryption.algorithm", &[]),
    ("ecmp.algorithm", &["ip_modulo", "ip_hash", "weighted_round_robin", "balanced_round_robin"]),
    ("ah", &["sha1", "sha256", "sha384", "sha512", "md5", "none"]),
    ("ecmp", &["enable", "max_path", "symmetric_return", "strict_source_path", "algorithm"]),
    ("ip_modulo", &[]),
    ("ip_hash", &["src_only", "use_port", "hash_seed"]),
    ("weighted_round_robin", &["interface"]),
    ("balanced_round_robin", &[]),
    ("static_route6", &["name", "destination", "interface", "nexthop", "preference"]),
    ("multicast.pim", &[
        "enable", "rpf_lookup_mode", "route_ageout_time", "if_timer_global", "group_permission", "ssm_address_space",
        "spt_threshold", "interface", "rp"
    ]),
    ("interface_group.pim", &[
        "enable", "assert_interval", "hello_interval", "join_prune_interval", "dr_priority", "bsr_border",
        "allowed_neighbors"
    ]),
    ("pim.group_permission", &[]),
    ("pim6.group_permission", &[]),
    ("interface_group.group_permission", &["any_source_multicast", "source_specific_multicast"]),
    ("pim.ssm_address_space", &["group_list"]),
    ("pim6.ssm_address_space", &["group_list"]),
    ("multicast.ssm_address_space", &["name", "group_address", "included"]),
    ("spt_threshold", &["name", "threshold"]),
    ("rp", &["local_rp", "external_rp"]),
    ("local_rp", &["static_rp", "candidate_rp"]),
    ("pim.rp.local_rp.static_rp", &["interface", "address", "override", "group_list"]),
    ("multicast.rp.local_rp.static_rp", &["interface", "address", "override", "group_addresses"]),
    ("pim6.rp.local_rp.static_rp", &["interface", "address", "override", "group_list"]),
    ("pim.rp.local_rp.candidate_rp", &["interface", "address", "priority", "advertisement_interval", "group_list"]),
    ("multicast.rp.local_rp.candidate_rp", &[
        "interface", "address", "priority", "advertisement_interval", "group_addresses"
    ]),
    ("pim6.rp.local_rp.candidate_rp", &["interface", "address", "priority", "advertisement_interval", "group_list"]),
    ("pim.rp.external_rp", &["name", "group_list", "override"]),
    ("multicast.rp.external_rp", &["name", "group_addresses", "override"]),
    ("pim6.rp.external_rp", &["name", "group_list", "override"]),
    ("pim6", &[
        "enable", "enable_embedded_rp", "rpf_lookup_mode", "if_timer_global", "group_permission", "route6_ageout_time",
        "ssm_address_space", "spt_threshold", "interface", "rp"
    ]),
    ("multicast.igmp", &["enable", "dynamic", "static"]),
    ("interface_group.igmp", &[
        "enable", "version", "mode", "max_query_response_time", "query_interval", "last_member_query_interval",
        "immediate_leave", "robustness", "max_groups", "max_sources", "router_alert_policing"
    ]),
    ("dynamic", &["interface"]),
    ("mld", &["enable", "dynamic", "static"]),
    ("msdp", &["enable", "global_timer", "global_authentication", "originator_id", "peer"]),
    ("originator_id", &["interface", "ip"]),
    ("interface_group", &["name", "description", "interface", "group_permission", "igmp", "pim"]),
    ("any_source_multicast", &["name", "group_address", "included"]),
    ("source_specific_multicast", &["name", "group_address", "source_address", "included"]),
    ("allowed_neighbors", &["name"]),
    ("global_inbound_distribute_list", &["access_list"]),
    ("global_outbound_distribute_list", &["access_list"]),
    ("interface_inbound_distribute_list", &["access_list", "metric"]),
    ("interface_outbound_distribute_list", &["access_list", "metric"]),
    ("destination_ip_group", &["name", "destination_ip", "enabled", "failure_condition"]),
];
