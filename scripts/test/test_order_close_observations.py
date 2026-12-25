#!/usr/bin/env python3
"""Offline evidence-oracle tests; no service, database, threads or compiler."""
import copy
import hashlib
import socket
import struct
import unittest
from order_close_observations import blocked_workers, concurrent_effects, concurrent_overlap, concurrent_terminals, require_new_runtime, runtime_peer
from test_order_close_application import expected


class FakeConnection:
    def __init__(self, data=None, error=None):
        self.data = data if data is not None else struct.pack("3i", 77, 1000, 1000)
        self.error = error
        self.calls = []

    def getsockopt(self, level, option, length):
        self.calls.append((level, option, length))
        if self.error:
            raise self.error
        return self.data


class RuntimeEvidence(unittest.TestCase):
    def test_peer_credentials_come_from_one_kernel_socket_observation(self):
        connection = FakeConnection()
        self.assertEqual(runtime_peer(connection), {"pid": 77, "uid": 1000, "gid": 1000})
        self.assertEqual(connection.calls, [(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"))])

    def test_unavailable_credentials_do_not_trigger_an_alternate_collector(self):
        connection = FakeConnection(error=PermissionError("simulated observation denial"))
        with self.assertRaises(RuntimeError):
            runtime_peer(connection)
        self.assertEqual(len(connection.calls), 1)

    def test_truncated_peer_response_is_rejected(self):
        with self.assertRaises(RuntimeError):
            runtime_peer(FakeConnection(data=b"bad"))

    def test_nonpositive_peer_pid_is_rejected(self):
        for pid in [0, -1]:
            with self.subTest(pid=pid), self.assertRaises(ValueError):
                runtime_peer(FakeConnection(data=struct.pack("3i", pid, 1000, 1000)))

    def test_invalid_peer_identity_is_rejected(self):
        with self.assertRaises(ValueError):
            runtime_peer(FakeConnection(data=struct.pack("3i", 77, -1, 1000)))

    def test_same_process_cannot_pass_as_a_restart(self):
        with self.assertRaises(ValueError):
            require_new_runtime({"pid": 77, "uid": 1000, "gid": 1000}, {"pid": 77, "uid": 1000, "gid": 1000})

    def test_new_peer_in_same_identity_domain_is_observable(self):
        require_new_runtime({"pid": 77, "uid": 1000, "gid": 1000}, {"pid": 78, "uid": 1000, "gid": 1000})

    def test_identity_change_is_not_a_same_domain_recovery(self):
        for current in [{"pid": 78, "uid": 1001, "gid": 1000}, {"pid": 78, "uid": 1000, "gid": 1001}]:
            with self.subTest(current=current), self.assertRaises(ValueError):
                require_new_runtime({"pid": 77, "uid": 1000, "gid": 1000}, current)

    def test_missing_or_boolean_peer_fields_are_not_observations(self):
        for previous in [None, {}, {"pid": True, "uid": 1000, "gid": 1000}]:
            with self.subTest(previous=previous), self.assertRaises(ValueError):
                require_new_runtime(previous, {"pid": 78, "uid": 1000, "gid": 1000})


class OverlapEvidence(unittest.TestCase):
    def setUp(self):
        self.jobs = [{"NUMBER": "100", "PID": "501", "UID": "1000", "STATE": "Running", "DATABASE_CONTEXT": "POSTGRESQL", "PROCESS_OBSERVATION": "CURRENT"},
                     {"NUMBER": "101", "PID": "502", "UID": "1000", "STATE": "Running", "DATABASE_CONTEXT": "POSTGRESQL", "PROCESS_OBSERVATION": "CURRENT"}]

    def test_two_distinct_current_native_processes_qualify_overlap(self):
        self.assertTrue(concurrent_overlap(self.jobs, 1000))

    def test_one_process_cannot_count_as_two_native_workers(self):
        self.jobs[1]["PID"] = "501"
        self.assertFalse(concurrent_overlap(self.jobs, 1000))

    def test_one_job_cannot_count_as_two_submissions(self):
        self.jobs[1]["NUMBER"] = "100"
        self.assertFalse(concurrent_overlap(self.jobs, 1000))

    def test_serial_or_terminal_states_do_not_prove_overlap(self):
        self.jobs[1]["STATE"] = "Completed"
        self.assertFalse(concurrent_overlap(self.jobs, 1000))

    def test_unbound_database_context_is_not_native_pg_overlap(self):
        self.jobs[1]["DATABASE_CONTEXT"] = "NONE"
        self.assertFalse(concurrent_overlap(self.jobs, 1000))

    def test_stale_or_unavailable_process_observation_is_rejected(self):
        self.jobs[1]["PROCESS_OBSERVATION"] = "UNAVAILABLE"
        self.assertFalse(concurrent_overlap(self.jobs, 1000))

    def test_different_submitting_uid_does_not_qualify_same_uid_test(self):
        self.jobs[1]["UID"] = "1001"
        self.assertFalse(concurrent_overlap(self.jobs, 1000))

    def test_missing_nonpositive_or_noncanonical_pid_is_rejected(self):
        for value in [None, "0", "-1", "0502", "bad"]:
            with self.subTest(value=value):
                self.jobs[1]["PID"] = value
                self.assertFalse(concurrent_overlap(self.jobs, 1000))


class ConcurrentEvidence(unittest.TestCase):
    def setUp(self):
        self.before = {"orders": [["B06", "1001", "WIDGET", "3", "19.99"],
                                  ["B06", "1002", "TAPE", "7", "0.10"],
                                  ["B06", "1003", "NUT", "2", "1.25"]],
                       "object_ids": {"ORDERS": "1", "ORDSTOCK": "2", "ORDCLOSE": "3"},
                       "stock": [["NUT", "93"], ["TAPE", "79"], ["WIDGET", "91"]],
                       "ledger": [["B04", "old", "4", "q1"]],
                       "spool": [["4", "ORDCLOSE", "1000", "USER", "90", "old-session", "ORDDEMO/ORDOUT", "q1", "Ready", "3", "old-digest"]],
                       "control": "B04:4".ljust(64)}
        self.after = copy.deepcopy(self.before)
        payload = expected("B06")
        self.after["stock"] = [["NUT", "91"], ["TAPE", "72"], ["WIDGET", "88"]]
        self.after["ledger"].append(["B06", payload, "5", "q1"])
        self.after["spool"].append(["5", "ORDCLOSE", "1000", "USER", "100", "producer-session", "ORDDEMO/ORDOUT", "q1", "Ready", str(len(payload.encode())), hashlib.sha256(payload.encode()).hexdigest()])
        self.after["control"] = "B06:5".ljust(64)

    def effects(self):
        return concurrent_effects(self.before, self.after, ["100", "101"], 1000)

    def test_one_close_retains_all_old_effects_and_actual_producer(self):
        self.assertEqual(self.effects(), "5")

    def test_incomplete_source_batch_cannot_justify_the_fixed_oracle(self):
        self.before["orders"].pop()
        self.after["orders"] = copy.deepcopy(self.before["orders"])
        with self.assertRaises(ValueError): self.effects()

    def test_double_stock_decrement_is_not_hidden_by_one_report(self):
        self.after["stock"][0][1] = "89"
        with self.assertRaises(ValueError): self.effects()

    def test_duplicate_intents_are_not_one_close(self):
        self.after["ledger"].append(self.after["ledger"][-1][:])
        with self.assertRaises(ValueError): self.effects()

    def test_old_ledger_cannot_be_rewritten(self):
        self.after["ledger"][0][1] = "changed"
        with self.assertRaises(ValueError): self.effects()

    def test_altered_new_payload_is_rejected(self):
        self.after["ledger"][-1][1] += "extra"
        with self.assertRaises(ValueError): self.effects()

    def test_missing_new_spool_is_rejected(self):
        self.after["spool"].pop()
        with self.assertRaises(ValueError): self.effects()

    def test_extra_output_is_rejected(self):
        self.after["spool"].append(self.after["spool"][-1][:])
        with self.assertRaises(ValueError): self.effects()

    def test_old_spool_cannot_disappear(self):
        self.after["spool"].pop(0)
        with self.assertRaises(ValueError): self.effects()

    def test_receipt_cannot_adopt_an_unrelated_job(self):
        self.after["spool"][-1][4] = "999"
        with self.assertRaises(ValueError): self.effects()

    def test_different_authenticated_uid_is_rejected(self):
        self.after["spool"][-1][2] = "1001"
        with self.assertRaises(ValueError): self.effects()

    def test_queue_identity_must_match_ledger(self):
        self.after["spool"][-1][7] = "replacement"
        with self.assertRaises(ValueError): self.effects()

    def test_report_length_and_digest_are_not_optional(self):
        self.after["spool"][-1][10] = "wrong"
        with self.assertRaises(ValueError): self.effects()

    def test_cancelled_new_report_is_not_a_successful_close(self):
        self.after["spool"][-1][8] = "Cancelled"
        with self.assertRaises(ValueError): self.effects()

    def test_control_must_point_to_the_original_receipt(self):
        self.after["control"] = "B06:99".ljust(64)
        with self.assertRaises(ValueError): self.effects()

    def test_catalog_replacement_is_not_ignored(self):
        self.after["object_ids"]["ORDSTOCK"] = "20"
        with self.assertRaises(ValueError): self.effects()

    def test_input_replacement_is_not_ignored(self):
        self.after["orders"][0][3] = "9"
        with self.assertRaises(ValueError): self.effects()

    def test_two_copies_of_one_job_are_not_concurrent_producers(self):
        with self.assertRaises(ValueError):
            concurrent_effects(self.before, self.after, ["100", "100"], 1000)

    def test_a_new_race_cannot_adopt_an_existing_batch_intent(self):
        self.before["ledger"].append(self.after["ledger"][-1][:])
        with self.assertRaises(ValueError): self.effects()

    def test_completed_pair_has_definite_outcomes(self):
        concurrent_terminals([{"NUMBER": "100", "STATE": "Completed"}, {"NUMBER": "101", "STATE": "Completed"}], {})

    def test_known_duplicate_and_lock_conflicts_are_recorded_not_retried(self):
        for code in ["23505", "55P03"]:
            with self.subTest(code=code):
                concurrent_terminals([{"NUMBER": "100", "STATE": "Completed"}, {"NUMBER": "101", "STATE": "Failed"}], {"101": f"SQLSTATE({code}) conflict"})

    def test_unknown_failure_cannot_pass_as_an_expected_conflict(self):
        with self.assertRaises(ValueError):
            concurrent_terminals([{"NUMBER": "100", "STATE": "Completed"}, {"NUMBER": "101", "STATE": "Failed"}], {"101": "SQLSTATE(XX000) unknown failure"})

    def test_interrupted_job_is_an_uncertain_outcome(self):
        with self.assertRaises(ValueError):
            concurrent_terminals([{"NUMBER": "100", "STATE": "Completed"}, {"NUMBER": "101", "STATE": "Interrupted"}], {})

    def test_no_completed_winner_cannot_pass(self):
        with self.assertRaises(ValueError):
            concurrent_terminals([{"NUMBER": "100", "STATE": "Failed"}, {"NUMBER": "101", "STATE": "Failed"}], {})


class BlockingEvidence(unittest.TestCase):
    def test_both_workers_wait_directly_for_owned_blocker(self):
        self.assertTrue(blocked_workers([['101','99'],['102','99']],['101','102'],'99'))
    def test_soft_block_chain_to_owned_blocker_is_valid(self):
        self.assertTrue(blocked_workers([['101','99'],['102','101']],['101','102'],'99'))
    def test_only_one_blocked_worker_does_not_prove_contention(self):
        self.assertFalse(blocked_workers([['101','99'],['102','']],['101','102'],'99'))
    def test_unrelated_lock_owner_cannot_be_adopted(self):
        self.assertFalse(blocked_workers([['101','99'],['102','103']],['101','102'],'99'))
    def test_cycle_without_owned_blocker_is_not_proof(self):
        self.assertFalse(blocked_workers([['101','102'],['102','101']],['101','102'],'99'))
    def test_duplicate_observation_is_not_two_workers(self):
        self.assertFalse(blocked_workers([['101','99'],['101','99']],['101','102'],'99'))
    def test_prepared_or_noncanonical_pid_is_rejected(self):
        for invalid in ['0','-1','0102','x',None]:
            self.assertFalse(blocked_workers([['101','99'],['102',invalid]],['101','102'],'99'))
    def test_blocker_cannot_be_a_worker(self):
        self.assertFalse(blocked_workers([['101','102'],['102','101']],['101','102'],'101'))


if __name__ == "__main__":
    unittest.main()
