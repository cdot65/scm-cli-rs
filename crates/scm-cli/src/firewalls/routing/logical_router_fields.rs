//! The fields of a logical router that the vendor's specification has, for [`Sent`](crate::shared::sent::Sent). A
//! service that drops an unknown field without an error would else lose a part of the routing.

/// By the name of the field around them. A name that is in several places, such as `interface`, has the fields of all of
/// them.
#[rustfmt::skip]
pub(super) const INSIDE: &[(&str, &[&str])] = &[
    // These two first: elsewhere, `authentication` is the name of a profile.
    ("esp.authentication", &["sha1", "sha256", "sha384", "sha512", "md5", "none"]),
    ("authentication", &[]),
    ("vrf", &[
        "name", "interface", "global_vrid", "zone_name", "sdwan_type", "failure_condition", "ping_count",
        "ping_interval", "admin_dists", "vr_admin_dists", "rib_filter", "bgp", "routing_table", "ospf", "ospfv3",
        "ecmp", "multicast", "rip", "destination_ip_group"
    ]),
    ("admin_dists", &[
        "static", "static_ipv6", "ospf_inter", "ospf_intra", "ospf_ext", "ospfv3_inter", "ospfv3_intra", "ospfv3_ext",
        "bgp_internal", "bgp_external", "bgp_local", "rip"
    ]),
    ("vr_admin_dists", &[
        "static", "static_ipv6", "ospf_int", "ospf_ext", "ospfv3_int", "ospfv3_ext", "ibgp", "ebgp", "rip"
    ]),
    ("rib_filter", &["ipv4", "ipv6"]),
    ("ipv4", &[
        "static", "bgp", "ospf", "rip", "summary_prefix", "suppress_map", "attribute_map", "unicast", "network"
    ]),
    ("static", &["route_map", "name", "interface", "group_address", "source_address"]),
    ("bgp", &[
        "route_map", "enable", "router_id", "local_as", "confederation_member_as", "install_route",
        "enforce_first_as", "fast_external_failover", "ecmp_multi_as", "default_local_preference",
        "graceful_shutdown", "always_advertise_network_route", "reject_default_route", "allow_redist_default_route",
        "as_format", "med", "aggregate", "graceful_restart", "global_bfd", "peer_group", "aggregate_routes",
        "redistribution_profile", "advertise_network", "policy", "redist_rules"
    ]),
    ("ospf", &[
        "route_map", "router_id", "enable", "rfc1583", "reject_default_route", "allow_redist_default_route",
        "flood_prevention", "spf_timer", "global_if_timer", "vr_timers", "global_bfd", "auth_profile",
        "redistribution_profile", "area", "export_rules", "graceful_restart"
    ]),
    ("rip", &[
        "route_map", "enable", "default_information_originate", "global_timer", "auth_profile",
        "redistribution_profile", "global_bfd", "global_inbound_distribute_list", "global_outbound_distribute_list",
        "interface"
    ]),
    ("ipv6", &[
        "static", "bgp", "ospf", "rip", "summary_prefix", "suppress_map", "attribute_map", "unicast", "network",
        "static_route"
    ]),
    ("med", &["always_compare_med", "deterministic_med_comparison"]),
    ("aggregate", &["aggregate_med"]),
    ("graceful_restart", &[
        "enable", "stale_route_time", "max_peer_restart_time", "local_restart_time", "grace_period", "helper_enable",
        "strict_LSA_checking", "max_neighbor_restart_time"
    ]),
    ("global_bfd", &["profile"]),
    ("peer_group", &[
        "name", "enable", "aggregated_confed_as_path", "soft_reset_with_stored_info", "type", "address_family",
        "filtering_profile", "connection_options", "peer"
    ]),
    ("type", &["ibgp", "ebgp", "ibgp_confed", "ebgp_confed", "ipv4", "ipv6", "normal", "stub", "nssa"]),
    ("ibgp", &["import_nexthop", "export_nexthop", "remove_private_as"]),
    ("ebgp", &["import_nexthop", "export_nexthop", "remove_private_as"]),
    ("ibgp_confed", &["import_nexthop", "export_nexthop"]),
    ("ebgp_confed", &["import_nexthop", "export_nexthop"]),
    ("address_family", &["ipv4", "ipv6"]),
    ("filtering_profile", &["ipv4", "ipv6"]),
    ("connection_options", &[
        "timers", "multihop", "authentication", "dampening", "local_as", "mode", "keep_alive_interval", "hold_time",
        "idle_hold_time", "min_route_adv_interval", "open_delay_time", "incoming_bgp_connection",
        "outgoing_bgp_connection", "max_prefixes"
    ]),
    ("peer", &[
        "name", "enable", "passive", "peer_as", "peering_type", "reflector_client",
        "subsequent_address_family_identifier", "enable_sender_side_loop_detection", "enable_mp_bgp", "inherit",
        "local_address", "peer_address", "max_prefixes", "connection_options", "bfd", "authentication", "max_sa",
        "inbound_sa_filter", "outbound_sa_filter"
    ]),
    ("subsequent_address_family_identifier", &["unicast", "multicast"]),
    ("inherit", &["yes", "no"]),
    ("no", &["address_family", "filtering_profile"]),
    ("local_address", &["interface", "ip"]),
    ("peer_address", &["ip", "fqdn"]),
    ("incoming_bgp_connection", &["remote_port", "allow"]),
    ("outgoing_bgp_connection", &["local_port", "allow"]),
    ("bfd", &["profile", "multihop"]),
    ("multihop", &["min_received_ttl"]),
    ("aggregate_routes", &["name", "description", "enable", "summary_only", "as_set", "same_med", "type"]),
    ("redistribution_profile", &["ipv4", "ipv6"]),
    ("advertise_network", &["ipv4", "ipv6"]),
    ("network", &["name", "unicast", "multicast", "backdoor"]),
    ("policy", &[
        "import", "export", "conditional_advertisement", "name", "enable", "used_by", "non_exist_filters",
        "advertise_filters", "aggregation"
    ]),
    ("import", &["rules"]),
    ("rules", &["name", "enable", "used_by", "match", "action"]),
    ("match", &[
        "afi", "safi", "route_table", "address_prefix", "nexthop", "from_peer", "med", "as_path", "community",
        "extended_community"
    ]),
    ("address_prefix", &["name", "exact"]),
    ("as_path", &["regex", "none", "remove", "prepend", "remove_and_prepend"]),
    ("community", &["regex", "none", "remove_all", "remove_regex", "append", "overwrite"]),
    ("extended_community", &["regex", "none", "remove_all", "remove_regex", "append", "overwrite"]),
    ("action", &["deny", "allow"]),
    ("allow", &["dampening", "update"]),
    ("update", &[
        "local_preference", "med", "weight", "nexthop", "origin", "as_path_limit", "as_path", "community",
        "extended_community"
    ]),
    ("export", &["rules"]),
    ("conditional_advertisement", &["policy"]),
    ("non_exist_filters", &["name", "enable", "match"]),
    ("advertise_filters", &["name", "enable", "match"]),
    ("aggregation", &["address"]),
    ("address", &[
        "name", "prefix", "enable", "summary", "as_set", "aggregate_route_attributes", "suppress_filters",
        "advertise_filters"
    ]),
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
    ("ip", &["static_route"]),
    ("static_route", &[
        "name", "destination", "interface", "nexthop", "admin_dist", "metric", "option", "route_table", "bfd",
        "path_monitor", "tag", "allow_loopback_src", "preference"
    ]),
    ("nexthop", &["receive", "discard", "ip_address", "ipv6_address", "fqdn", "next_lr", "next_vr", "tunnel"]),
    ("option", &["passive"]),
    ("route_table", &["unicast", "multicast", "both", "no_install"]),
    ("path_monitor", &["enable", "failure_condition", "hold_time", "monitor_destinations"]),
    ("monitor_destinations", &[
        "name", "enable", "source", "source_override", "destination", "destination_fqdn", "interval", "count"
    ]),
    ("flood_prevention", &["hello", "lsa"]),
    ("hello", &["enable", "max_packet"]),
    ("lsa", &["enable", "max_packet"]),
    ("vr_timers", &["spf_calculation_delay", "lsa_interval"]),
    ("auth_profile", &["name", "password", "md5", "spi", "esp", "ah"]),
    ("md5", &["name", "key", "preferred"]),
    ("area", &["name", "authentication", "type", "range", "vr_range", "interface", "virtual_link"]),
    ("normal", &["abr"]),
    ("abr", &["import_list", "export_list", "inbound_filter_list", "outbound_filter_list"]),
    ("stub", &["no_summary", "accept_summary", "default_route_metric", "default_route", "abr"]),
    ("default_route", &["disable", "advertise"]),
    ("advertise", &["metric", "type"]),
    ("nssa", &["no_summary", "accept_summary", "default_information_originate", "nssa_ext_range", "abr"]),
    ("default_information_originate", &["metric", "metric_type"]),
    ("nssa_ext_range", &["name", "advertise", "suppress"]),
    ("range", &["name", "substitute", "advertise"]),
    ("vr_range", &["name", "advertise", "suppress"]),
    ("interface", &[
        "name", "enable", "mtu_ignore", "passive", "priority", "link_type", "metric", "authentication", "bfd",
        "timing", "vr_timing", "weight", "description", "dr_priority", "send_bsm", "if_timer", "neighbor_filter",
        "version", "robustness", "group_filter", "max_groups", "max_sources", "query_profile",
        "router_alert_policing", "mode", "split_horizon", "interface_inbound_distribute_list",
        "interface_outbound_distribute_list"
    ]),
    ("link_type", &["broadcast", "p2p", "p2mp"]),
    ("p2mp", &["neighbor"]),
    ("neighbor", &["name", "priority"]),
    ("vr_timing", &["hello_interval", "dead_counts", "retransmit_interval", "transit_delay", "gr_delay"]),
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
    ("ecmp", &["enable", "max_path", "symmetric_return", "strict_source_path", "algorithm"]),
    ("algorithm", &["ip_modulo", "ip_hash", "weighted_round_robin", "balanced_round_robin"]),
    ("ip_hash", &["src_only", "use_port", "hash_seed"]),
    ("weighted_round_robin", &["interface"]),
    ("multicast", &[
        "enable", "enable_v6", "mode", "route_ageout_time", "static_route", "static_route6", "pim", "pim6", "igmp",
        "mld", "msdp", "interface_group", "ssm_address_space", "spt_threshold", "rp"
    ]),
    ("static_route6", &["name", "destination", "interface", "nexthop", "preference"]),
    ("pim", &[
        "enable", "rpf_lookup_mode", "route_ageout_time", "if_timer_global", "group_permission", "ssm_address_space",
        "spt_threshold", "interface", "rp", "assert_interval", "hello_interval", "join_prune_interval", "dr_priority",
        "bsr_border", "allowed_neighbors"
    ]),
    ("ssm_address_space", &["group_list", "name", "group_address", "included"]),
    ("spt_threshold", &["name", "threshold"]),
    ("rp", &["local_rp", "external_rp"]),
    ("local_rp", &["static_rp", "candidate_rp"]),
    ("static_rp", &["interface", "address", "override", "group_list", "group_addresses"]),
    ("candidate_rp", &[
        "interface", "address", "priority", "advertisement_interval", "group_list", "group_addresses"
    ]),
    ("external_rp", &["name", "group_list", "override", "group_addresses"]),
    ("pim6", &[
        "enable", "enable_embedded_rp", "rpf_lookup_mode", "if_timer_global", "group_permission",
        "route6_ageout_time", "ssm_address_space", "spt_threshold", "interface", "rp"
    ]),
    ("igmp", &[
        "enable", "dynamic", "static", "version", "mode", "max_query_response_time", "query_interval",
        "last_member_query_interval", "immediate_leave", "robustness", "max_groups", "max_sources",
        "router_alert_policing"
    ]),
    ("dynamic", &["interface"]),
    ("mld", &["enable", "dynamic", "static"]),
    ("msdp", &["enable", "global_timer", "global_authentication", "originator_id", "peer"]),
    ("originator_id", &["interface", "ip"]),
    ("interface_group", &["name", "description", "interface", "group_permission", "igmp", "pim"]),
    ("group_permission", &["any_source_multicast", "source_specific_multicast"]),
    ("any_source_multicast", &["name", "group_address", "included"]),
    ("source_specific_multicast", &["name", "group_address", "source_address", "included"]),
    ("allowed_neighbors", &["name"]),
    ("global_inbound_distribute_list", &["access_list"]),
    ("global_outbound_distribute_list", &["access_list"]),
    ("interface_inbound_distribute_list", &["access_list", "metric"]),
    ("interface_outbound_distribute_list", &["access_list", "metric"]),
    ("destination_ip_group", &["name", "destination_ip", "enabled", "failure_condition"]),
];
