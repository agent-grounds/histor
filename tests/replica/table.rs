//! Every replica integration test, which the runner runs inside the
//! isolation as `cargo test` runs it outside: each is a plain function in
//! the `replica-proof` build, by
//! `#[cfg_attr(not(feature = "replica-proof"), test)]` at its source.
//! [`check`] holds this table to the sources, so a test added there and not
//! here, or marked a plain `#[test]` the runner cannot call, fails the run.
//! §FS-acceptance.7 item 6

use std::collections::BTreeSet;
use std::path::Path;

/// A test's name, `module::function`, and the function.
macro_rules! t {
    ($m:ident::$f:ident) => {
        (
            concat!(stringify!($m), "::", stringify!($f)),
            crate::$m::$f as fn(),
        )
    };
    ($m:ident::$s:ident::$f:ident) => {
        (
            concat!(stringify!($m), "::", stringify!($s), "::", stringify!($f)),
            crate::$m::$s::$f as fn(),
        )
    };
}

pub const TESTS: &[(&str, fn())] = &[
    t!(replica_ack_bounds::a_statement_it_cannot_write_privately_never_ran),
    t!(replica_ack_bounds::an_acknowledgement_it_cannot_store_ends_io_failed_and_is_never_echoed),
    t!(replica_ack_bounds::a_hello_echoes_at_most_1024_and_the_rest_wait),
    t!(replica_ack_bounds::more_than_1024_acknowledgements_in_a_session_break_the_protocol),
    t!(replica_ack_bounds::a_session_verifies_its_acknowledgements_within_its_budget),
    t!(replica_ack_bounds::a_session_shares_its_budget_among_its_scopes),
    t!(replica_ack_faults::a_forged_acknowledgement_holds_every_unit_of_its_run),
    t!(replica_ack_faults::a_fault_ends_every_scope_refused_but_one_whose_own_code_sticks),
    t!(replica_ack_faults::a_fault_ends_a_scope_home_refused_with_its_code),
    t!(replica_ack_faults::a_fault_that_cannot_be_recorded_ends_the_run_io_failed),
    t!(replica_ack_faults::an_unrecorded_fault_ends_the_scope_it_was_found_on_io_failed),
    t!(replica_ack_faults::each_scope_a_fault_is_found_on_ends_with_that_faults_code),
    t!(replica_acks::only_an_acknowledgement_bound_to_a_covered_intent_passes),
    t!(replica_acks::a_bad_signature_is_an_organization_fault_and_an_unrun_verifier_none),
    t!(replica_answers::a_unit_is_cut_between_any_two_of_its_frames),
    t!(replica_answers::answers_are_held_to_their_page),
    t!(replica_answers::an_object_staged_in_the_unit_is_asked_once),
    t!(replica_answers::a_record_that_is_not_the_offers_head_is_refused),
    t!(replica_answers::the_hellos_record_cap_below_the_entrys_is_the_cap),
    t!(replica_behind_repair::a_behind_scope_answers_an_outside_id_gone_and_a_held_id_is_a_fault),
    t!(replica_behind_repair::a_carried_id_asked_of_a_behind_or_diverged_scope_is_an_organization_fault),
    t!(replica_config::a_configuration_that_is_no_small_regular_file_is_usage),
    t!(replica_config::the_state_modes_hold_whatever_the_umask),
    t!(replica_config::the_rotation_offers_the_next_scope_first),
    t!(replica_config::offline_stdio_and_a_long_hold_reach_the_hello),
    t!(replica_confirm::erase_confirm_erases_in_a_frozen_epoch_and_for_a_retired_entry),
    t!(replica_confirm::erase_confirm_refuses_before_the_store),
    t!(replica_confirm::erase_confirm_refuses_a_vault_of_another_scope),
    t!(replica_confirm::erase_confirm_waits_for_the_vault_lock_within_its_bound),
    t!(replica_confirm::a_target_it_cannot_delete_is_io_failed_after_the_result_of_one_it_did),
    t!(replica_cut::a_cut_lets_a_commit_under_way_finish_and_sends_no_receipt),
    t!(replica_cut::a_cut_repair_batch_writes_its_line),
    t!(replica_deadline::a_session_past_its_deadline_is_cut),
    t!(replica_e2e::send_admits_records_then_nothing_then_what_is_new),
    t!(replica_e2e::a_refused_unit_leaves_home_as_it_was),
    t!(replica_e2e::a_witness_verifier_added_to_the_scope_file_is_policy_unpinned),
    t!(replica_e2e_ack_refusals::an_erasure_is_withheld_and_only_a_signed_bound_acknowledgement_counts),
    t!(replica_e2e_ack_refusals::a_forged_or_empty_signature_holds_every_unit_until_a_resume_of_its_fault),
    t!(replica_e2e_acks::an_erasure_home_confirmed_is_acknowledged_verified_echoed_and_relayed_no_more),
    t!(replica_e2e_acks::an_intent_carried_into_a_new_epoch_is_never_pending_there),
    t!(replica_e2e_epoch::a_refused_live_record_set_aside_for_a_corrected_one_is_judged_afresh),
    t!(replica_e2e_epoch::a_record_replaced_after_the_sender_accepted_its_own_is_refused),
    t!(replica_e2e_hold::records_younger_than_the_hold_wait_and_an_attended_zero_hold_sends_them),
    t!(replica_e2e_hold::a_rewritten_origin_sticks_across_runs_and_no_resume_clears_it),
    t!(replica_e2e_hold::an_origin_rewritten_while_a_unit_is_under_way_aborts_it_and_sticks),
    t!(replica_e2e_home::a_held_session_lock_and_a_suspension_refuse_and_leave_nothing),
    t!(replica_e2e_home::a_spent_day_budget_waits_for_the_next_day),
    t!(replica_e2e_home::a_home_that_lost_its_copy_has_regressed),
    t!(replica_e2e_home::send_and_status_need_no_home_directory),
    t!(replica_e2e_resume::a_receipt_lost_after_commit_is_taken_up_by_the_next_run),
    t!(replica_e2e_resume::an_erasure_that_reaches_a_unit_under_way_aborts_it),
    t!(replica_e2e_resume::objects_home_lost_or_holds_corrupt_are_sent_again),
    t!(replica_e2e_resume::a_receive_that_dies_in_a_commit_is_taken_up_by_the_next_run),
    t!(replica_e2e_wire::units_past_one_data_frame_and_past_the_session_budget),
    t!(replica_e2e_wire::send_over_stdio_cross_wired_with_receive),
    t!(replica_e2e_wire::several_scopes_in_one_session_one_not_enrolled),
    t!(replica_epoch_accept::a_control_that_fails_a_check_changes_nothing_and_is_a_fault),
    t!(replica_epoch_accept::a_control_whose_verifier_never_runs_is_not_accepted),
    t!(replica_epoch_accept::a_valid_control_clears_the_sticky_code_and_the_next_run_sends_from_genesis),
    t!(replica_epoch_accept::a_valid_control_clears_origin_rewritten),
    t!(replica_epoch_accept::a_shrinking_carried_set_is_refused),
    t!(replica_epoch_accept::a_corrected_record_is_judged_afresh_and_an_accepted_one_never_replaced),
    t!(replica_epoch_bindings::every_binding_that_fails_is_a_fault_and_changes_nothing),
    t!(replica_epoch_bindings::the_rewritten_observations_go_to_evidence_and_the_next_run_sends),
    t!(replica_epoch_bindings::a_carried_id_is_never_sized_served_or_repaired),
    t!(replica_epoch_bindings::a_scope_without_its_chain_or_its_record_judges_nothing),
    t!(replica_epoch_bindings::a_crash_before_the_new_state_keeps_the_old_epoch),
    t!(replica_epoch_home::a_short_control_is_relayed_to_no_epoch),
    t!(replica_epoch_home::an_earlier_vault_home_cannot_read_makes_no_epoch),
    t!(replica_epoch_home::every_earlier_vault_is_read_not_only_the_last),
    t!(replica_epoch_home::a_live_epoch_takes_no_record_but_the_one_the_hello_names),
    t!(replica_epoch_hook::an_enrolling_epoch_whose_control_fails_is_said),
    t!(replica_epoch_hook::a_lookup_never_answers_from_another_scope_beside_a_failing_control),
    t!(replica_epoch_package::the_image_of_an_epoch_is_a_package_beside_its_unchanged_vault),
    t!(replica_epoch_package::a_crash_before_the_rename_publishes_neither_part),
    t!(replica_epoch_package::after_a_restore_the_owner_erases_what_the_chain_references),
    t!(replica_epoch_package::no_store_sources_or_restore_file_imports_the_replica),
    t!(replica_epoch_package::a_home_re_enrolled_from_a_package_keeps_its_carried_set),
    t!(replica_epoch_package::a_restored_origin_sends_once_its_owner_erases_the_carried_targets),
    t!(replica_epoch_readers::a_replica_epoch_withholds_its_carried_set_from_every_reader),
    t!(replica_epoch_readers::a_missing_or_invalid_control_fails_verify_and_refuses_reads),
    t!(replica_epoch_refusals::a_failing_control_refuses_reads_among_several_scopes_and_writes),
    t!(replica_epoch_refusals::a_record_of_another_epoch_or_a_relative_control_does_not_pass),
    t!(replica_epoch_refusals::the_verifier_sees_only_a_private_copy),
    t!(replica_epoch_refusals::a_failing_control_is_verify_s_only_finding_beside_a_witness),
    t!(replica_epoch_refusals::a_package_is_refused_unless_every_file_is_a_verified_regular_one),
    t!(replica_epoch_rewritten::a_covered_intent_the_rewritten_chain_keeps_is_required),
    t!(replica_epoch_rewritten::an_erase_intent_home_never_received_is_not_required),
    t!(replica_epochs::case_one_a_later_epoch_admits_the_corrected_chain_without_x),
    t!(replica_epochs::case_two_a_carried_id_is_never_asked_for_in_any_later_epoch),
    t!(replica_epochs::home_makes_no_epoch_under_a_control_it_cannot_take),
    t!(replica_epochs::another_epoch_is_relayed_the_control_and_a_rejected_record_is_refused),
    t!(replica_erase::a_new_intent_before_an_object_aborts_with_no_byte_sent),
    t!(replica_erase::an_erasure_between_units_defers_the_next_unit),
    t!(replica_erase::a_later_record_asks_again_for_an_object_answered_gone),
    t!(replica_erase::the_same_record_asking_again_for_an_object_answered_gone_is_forbidden),
    t!(replica_erasure::erase_confirm_deletes_only_the_targets_and_a_rerun_changes_nothing),
    t!(replica_erasure::erase_confirm_refuses_what_is_no_intent_or_no_enrolled_epoch),
    t!(replica_erasure::a_rerun_completes_an_erase_confirm_stopped_after_one_deletion),
    t!(replica_erasure::erase_confirm_refuses_an_origin_vault),
    t!(replica_faults::a_second_fault_chains_to_the_first_and_only_a_resume_of_the_last_clears),
    t!(replica_faults::a_fault_or_a_code_that_cannot_be_written_is_io_failed),
    t!(replica_faults::a_verifier_that_never_exits_is_killed_at_the_stall),
    t!(replica_first::a_refused_first_commit_keeps_what_a_vault_without_head_holds),
    t!(replica_first::a_first_commit_that_dies_removing_its_vault_is_completed_next),
    t!(replica_frames::a_frame_outside_the_protocol_ends_the_session),
    t!(replica_frames::a_later_record_asking_again_for_a_served_id_ends_the_session),
    t!(replica_frames::a_state_frame_that_is_not_the_scope_s_ends_the_session),
    t!(replica_frames::a_receipt_that_is_not_the_unit_s_ends_the_session),
    t!(replica_frames::home_s_refusals_carry_only_codes_home_may_send),
    t!(replica_frames::a_sender_only_code_in_a_unit_is_replica_refused),
    t!(replica_frames::a_sender_only_code_refusing_the_session_is_replica_refused),
    t!(replica_handshake::an_extra_argument_or_a_global_option_exits_2_before_reading_stdin),
    t!(replica_handshake::ssh_original_command_changes_nothing),
    t!(replica_handshake::a_missing_or_self_owned_enrollment_is_usage_with_no_frame),
    t!(replica_handshake::a_umask_masking_a_bit_of_0750_refuses_before_reading_stdin),
    t!(replica_handshake::sessions::an_enrollment_missing_a_limit_is_refused),
    t!(replica_handshake::sessions::a_retired_or_unknown_uid_is_refused_scope_forbidden_exit_1),
    t!(replica_handshake::sessions::protocol_2_is_unsupported_with_no_state_frame),
    t!(replica_handshake::sessions::a_second_concurrent_receive_gets_lock_failed_at_once),
    t!(replica_handshake::sessions::stderr_after_a_refusal_is_one_envelope_without_peer_bytes),
    t!(replica_hold::a_record_seen_25_hours_ago_is_sent_and_one_seen_23_hours_ago_is_held),
    t!(replica_hold::a_backdated_body_time_still_waits),
    t!(replica_hold::a_failed_transport_still_observes_and_a_fork_between_two_is_rewritten),
    t!(replica_hold::each_fork_and_a_truncation_is_rewritten_and_sticks),
    t!(replica_hold::a_regressed_home_sticks),
    t!(replica_hold::a_short_hold_from_a_pipe_is_usage),
    t!(replica_hold::a_disposal_while_the_hold_is_pending_is_unchanged),
    t!(replica_hold::a_zero_hold_from_a_terminal_sends_what_was_just_seen),
    t!(replica_hold_clock::a_longer_hold_from_the_configuration_or_the_flag_is_applied),
    t!(replica_hold_clock::a_release_past_the_year_9999_is_shown_null),
    t!(replica_hold_clock::a_run_of_one_scope_observes_every_configured_scope),
    t!(replica_hold_clock::a_cut_is_first_seen_when_it_is_read),
    t!(replica_home::listed_objects_are_repaired_and_an_erased_one_is_refused),
    t!(replica_home::what_admission_creates_has_the_replica_modes),
    t!(replica_home::a_ledger_past_a_month_boundary_starts_the_next_file),
    t!(replica_home::suspensions_refuse_scopes_and_session_refusals_exit_1),
    t!(replica_home::a_compressible_object_is_stored_compressed_in_bounded_memory),
    t!(replica_home::a_crash_leaves_buffers_the_next_session_reclaims),
    t!(replica_hostile::a_misbehaving_home_ends_the_session_with_nothing_sent),
    t!(replica_hostile::an_erasure_in_flight_aborts_the_unit_and_the_next_carries_it),
    t!(replica_hostile::a_sender_killed_at_any_step_resumes_with_no_duplicate),
    t!(replica_hostile::a_crash_in_the_second_unit_keeps_the_first_receipt),
    t!(replica_judge::a_diverged_behind_or_regressed_home_is_sent_nothing),
    t!(replica_judge::a_verdict_that_does_not_fit_the_head_is_a_violation),
    t!(replica_judge::a_lost_receipt_resumes_with_no_duplicate),
    t!(replica_judge::a_need_in_three_pages_is_answered_page_by_page),
    t!(replica_judge::a_refusal_of_the_scope_ends_it_and_keeps_an_unpinned_policy),
    t!(replica_judge::a_session_refused_before_the_hello_is_read_ends_with_homes_code),
    t!(replica_judge::send_over_the_real_receive_agrees_a_level_scope),
    t!(replica_late::a_late_refusal_is_read_in_the_next_scope_and_keeps_the_sender_s_code),
    t!(replica_late::a_late_refusal_ends_a_held_scope_with_home_s_code),
    t!(replica_late::a_unit_aborted_before_home_s_empty_page_is_not_restarted),
    t!(replica_limits::a_buffer_swapped_or_changed_before_its_restage_is_refused),
    t!(replica_limits::a_stalled_peer_is_cut),
    t!(replica_limits::half_marks_a_record_of_half_the_cap_and_one_byte_over_is_refused),
    t!(replica_limits::each_object_is_held_to_its_cap_and_each_unit_to_the_budgets),
    t!(replica_limits::a_full_quota_refuses_the_unit_and_the_next_scope_goes_on),
    t!(replica_limits::a_refused_unit_exposes_only_its_own_restaged_objects),
    t!(replica_lock::a_held_vault_lock_refuses_the_unit),
    t!(replica_lock::a_vault_lock_freed_within_the_wait_lets_the_unit_commit),
    t!(replica_lock::a_repair_waits_for_the_vault_lock_within_its_bound),
    t!(replica_offer::a_lost_receipt_is_taken_up_and_a_head_past_the_offer_is_behind),
    t!(replica_open::a_fifo_a_symlink_and_a_hardlink_are_refused),
    t!(replica_open::a_file_another_uid_owns_is_refused),
    t!(replica_open::a_chain_it_cannot_read_is_refused_with_no_case),
    t!(replica_open::a_swapped_intermediate_directory_is_read),
    t!(replica_open::an_object_rewritten_mid_read_is_object_mismatch),
    t!(replica_open::crafted_frames_end_the_scope_before_any_record),
    t!(replica_open::an_oversized_record_is_refused_on_every_run),
    t!(replica_open::a_missing_object_no_erasure_withholds_is_bytes_missing),
    t!(replica_open::a_last_data_frame_waits_for_the_check_of_the_end),
    t!(replica_receive::a_unit_fast_forwards_a_new_epoch_and_then_is_noop),
    t!(replica_receive::a_unit_cut_by_the_end_of_input_leaves_the_committed_ones),
    t!(replica_receive::a_refused_scope_does_not_stop_the_next),
    t!(replica_receive::a_gone_object_needs_an_erasure_of_the_unit),
    t!(replica_receive::each_record_is_checked_before_any_need),
    t!(replica_receive::ten_thousand_objects_arrive_in_three_pages),
    t!(replica_receive::a_scope_gets_its_own_copy_of_an_object_another_holds),
    t!(replica_receive::an_object_mismatch_leaves_no_trace),
    t!(replica_receive::a_shared_device_refuses_to_start),
    t!(replica_relay::an_acknowledgement_is_relayed_verbatim_until_echoed_and_never_after),
    t!(replica_relay::the_resume_record_goes_in_the_first_state_frame_alone),
    t!(replica_relay::a_state_frame_relays_within_its_cap_and_the_rest_wait),
    t!(replica_relay_bounds::a_frozen_epochs_acknowledgement_is_relayed_but_never_beside_a_control),
    t!(replica_relay_bounds::an_acked_line_past_its_cap_is_not_written_and_its_acknowledgement_is_relayed),
    t!(replica_relay_bounds::a_session_reads_1024_acknowledgements_in_the_hellos_order),
    t!(replica_relay_bounds::an_acknowledgement_the_guard_refuses_is_not_relayed),
    t!(replica_repair::a_repair_page_asks_only_what_a_record_names),
    t!(replica_repair::a_replacement_that_is_not_the_object_replaces_nothing),
    t!(replica_repair::a_batch_refused_after_a_replacement_writes_its_line),
    t!(replica_resume::only_a_resume_of_this_fault_clears_the_organization),
    t!(replica_resume::no_resume_clears_a_scopes_own_code),
    t!(replica_send::two_units_are_sent_and_each_receipt_is_stored),
    t!(replica_send::a_bad_form_is_usage_before_the_configuration_is_read),
    t!(replica_send::the_configuration_holds_at_least_a_day_and_knows_its_keys),
    t!(replica_send::identity_conflict_refuses_one_scope_and_exits_1),
    t!(replica_send::a_second_run_is_lock_failed_and_a_writable_state_is_usage),
    t!(replica_send::an_early_exit_is_transport_failed_and_keeps_the_receipt),
    t!(replica_send::mixed_outcomes_print_three_envelopes_and_exit_1),
    t!(replica_send_limits::home_s_lower_limits_are_checked_before_any_record),
    t!(replica_send_limits::an_object_past_a_session_s_small_remainder_is_too_large_for_the_unit),
    t!(replica_send_limits::only_the_bytes_a_unit_brings_count_against_the_session),
    t!(replica_send_limits::a_rewritten_origin_is_origin_rewritten),
    t!(replica_send_limits::an_unreadable_state_file_is_io_failed_and_not_offered),
    t!(replica_send_repair::a_receipted_id_is_served_and_one_a_new_intent_erases_is_gone),
    t!(replica_send_repair::an_intent_past_the_receipt_withholds_its_target_from_repair),
    t!(replica_send_repair::a_repair_of_an_id_named_past_the_receipt_is_a_violation),
    t!(replica_send_repair::a_refused_scope_answers_repair_ids_gone),
    t!(replica_send_repair::an_unreadable_repair_object_is_gone_and_ends_the_scope),
    t!(replica_send_repair::more_repair_ids_than_a_list_holds_is_a_violation),
    t!(replica_send_repair::a_repair_read_that_fails_after_its_header_ends_the_session),
    t!(replica_session::the_day_budget_counts_the_days_lines_alone),
    t!(replica_session::the_ledger_carries_the_sticky_and_origin_and_never_an_unenrolled_scope),
    t!(replica_session::a_tree_or_incoming_receive_cannot_list_refuses_to_start),
    t!(replica_session::a_peer_whose_bytes_keep_coming_is_never_cut),
    t!(replica_status::status_shows_the_local_state_with_no_transport),
    t!(replica_status::a_record_at_sixty_percent_of_the_cap_is_flagged),
    t!(replica_status::status_refuses_a_state_it_cannot_trust_or_read),
    t!(replica_status::an_unreadable_origin_is_null),
    t!(replica_status::status_answers_while_a_send_holds_the_lock),
    t!(replica_status::a_last_run_far_back_in_the_log_is_found),
    t!(replica_sticky_repair::a_rewritten_scope_answers_every_repair_id_gone_with_no_fault),
    t!(replica_sticky_repair::a_regressed_scope_found_rewritten_says_so_and_makes_no_fault),
    t!(replica_sticky_repair::a_regressed_scope_keeps_its_code_when_home_refuses_it_in_repair),
    t!(replica_sticky_repair::a_regressed_scope_keeps_its_code_when_home_asks_for_held_bytes),
    t!(replica_sticky_repair::an_organization_fault_answers_gone_and_records_a_second_fault),
    t!(replica_timers::a_home_that_never_answers_is_transport_failed_within_the_stall),
    t!(replica_timers::a_child_that_outlives_bye_is_killed_after_the_grace),
    t!(replica_timers::a_stdio_run_that_stalls_still_logs_its_outcome),
    t!(replica_unreadable::faults_it_cannot_read_offer_no_scope),
    t!(replica_unreadable::observations_it_cannot_read_fail_the_scope),
    t!(replica_unreadable::a_sticky_code_it_cannot_read_fails_the_scope),
    t!(replica_verdict::an_unknown_kind_refuses_one_scope_while_a_second_proceeds),
    t!(replica_verdict::behind_and_diverged_leave_the_tree_unchanged),
    t!(replica_verdict::an_epoch_control_that_does_not_verify_is_invalid),
    t!(replica_verdict::a_control_that_changes_while_it_is_verified_is_invalid),
    t!(replica_verdict::ids_sharing_an_8_hex_prefix_get_distinct_paths),
];

/// The replica tests `tests/integration` declares, as `module::function`,
/// a nested module's with its name: what [`TESTS`] must hold.
pub fn declared(repo: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let dir = repo.join("tests/integration");
    let mut files: Vec<_> = (std::fs::read_dir(&dir).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("replica_"))
        })
        .collect();
    files.sort();
    for f in files {
        let module = f.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let (mut nested, mut armed) = (None, false);
        for line in text.lines() {
            if let Some(m) = line
                .strip_prefix("pub mod ")
                .and_then(|r| r.strip_suffix(" {"))
            {
                nested = Some(m.to_string());
            }
            let attribute = line.trim();
            if attribute == "#[test]"
                || attribute == r#"#[cfg_attr(not(feature = "replica-proof"), test)]"#
            {
                armed = true;
            } else if let Some(rest) = (attribute.strip_prefix("pub fn "))
                .or_else(|| attribute.strip_prefix("fn "))
                .filter(|_| armed)
            {
                let name = rest.split('(').next().unwrap_or_default();
                let inner = nested.as_ref().filter(|_| line.starts_with(' '));
                out.insert(match inner {
                    Some(n) => format!("{module}::{n}::{name}"),
                    None => format!("{module}::{name}"),
                });
                armed = false;
            }
        }
    }
    out
}

/// What differs between [`TESTS`] and the sources.
pub fn check(repo: &Path) -> Vec<String> {
    let held: BTreeSet<String> = TESTS.iter().map(|(n, _)| n.to_string()).collect();
    let declared = declared(repo);
    let mut out: Vec<String> = (declared.difference(&held))
        .map(|n| format!("the runner's table lacks the test {n}"))
        .collect();
    out.extend(
        (held.difference(&declared))
            .map(|n| format!("the table names {n}, which no source declares")),
    );
    out
}
