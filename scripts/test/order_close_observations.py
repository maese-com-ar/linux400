"""Evidence checks only; these helpers never execute a runtime or database."""
import hashlib
import socket
import struct
from test_order_close_application import expected

CONTRACT = "order-close-pf-v2"


def runtime_peer(connection):
    """Kernel-supplied Unix peer credentials; no /proc or substitute collector."""
    if not hasattr(socket, "SO_PEERCRED"):
        raise RuntimeError("SO_PEERCRED unavailable; runtime process change cannot be observed")
    try:
        raw = connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"))
        pid, uid, gid = struct.unpack("3i", raw)
    except (OSError, struct.error) as error:
        raise RuntimeError("Runtime peer credentials unavailable; no retry") from error
    peer = {"pid": pid, "uid": uid, "gid": gid}
    validate_peer(peer)
    return peer


def validate_peer(peer):
    if not isinstance(peer, dict) or any(type(peer.get(k)) is not int for k in ("pid", "uid", "gid")):
        raise ValueError("Missing or invalid runtime peer credentials")
    if peer["pid"] <= 0 or peer["uid"] < 0 or peer["gid"] < 0:
        raise ValueError("Invalid runtime peer process or identity")


def require_new_runtime(previous, current):
    validate_peer(previous)
    validate_peer(current)
    if (previous["uid"], previous["gid"]) != (current["uid"], current["gid"]):
        raise ValueError("Runtime peer identity domain changed")
    if previous["pid"] == current["pid"]:
        raise ValueError("Same runtime peer PID; reconnect does not prove a new runtime process")


def concurrent_overlap(jobs, uid):
    """Require two current native processes, not two labels or a stale PID."""
    try:
        if len(jobs) != 2:
            return False
        for field in ("NUMBER", "PID"):
            values = [job[field] for job in jobs]
            if len(set(values)) != 2 or any(not isinstance(v, str) or not v.isascii() or not v.isdecimal() or str(int(v)) != v or int(v) <= 0 for v in values):
                return False
        return all(job["STATE"] == "Running" and job["DATABASE_CONTEXT"] == "POSTGRESQL" and job["PROCESS_OBSERVATION"] == "CURRENT" and job["UID"] == str(uid) for job in jobs)
    except (KeyError, TypeError):
        return False


def concurrent_terminals(jobs, logs):
    if len(jobs) != 2 or len({job["NUMBER"] for job in jobs}) != 2:
        raise ValueError("Two distinct submitted jobs are required")
    states = [job["STATE"] for job in jobs]
    if "Completed" not in states or any(state not in {"Completed", "Failed"} for state in states):
        raise ValueError("Concurrent submissions lack a completed winner or have uncertain outcomes")
    for job in jobs:
        if job["STATE"] == "Failed" and not any(
            code in logs.get(job["NUMBER"], "") for code in ("SQLSTATE(23505)", "SQLSTATE(55P03)")
        ):
            raise ValueError("Concurrent failure is not an observed duplicate/lock conflict; inspect retained job log")


def concurrent_effects(before, after, numbers, uid):
    """Oracle for B06, whose three inputs are explicitly copied from seed B01."""
    if len(numbers) != 2 or len(set(numbers)) != 2:
        raise ValueError("Two distinct producer jobs are required")
    if before["orders"] != after["orders"] or before["object_ids"] != after["object_ids"]:
        raise ValueError("Concurrent test changed inputs or catalog identity")
    wanted_orders = [["B06", "1001", "WIDGET", "3", "19.99"],
                     ["B06", "1002", "TAPE", "7", "0.10"],
                     ["B06", "1003", "NUT", "2", "1.25"]]
    if [row for row in before["orders"] if row[0] == "B06"] != wanted_orders:
        raise ValueError("Concurrent oracle requires the exact explicit B06 inputs")
    def stock(rows):
        if len(rows) != 3 or {row[0] for row in rows} != {"NUT", "TAPE", "WIDGET"}:
            raise ValueError("Unexpected stock rows")
        values = {}
        for sku, value in rows:
            if not isinstance(value, str) or not value.isascii() or not value.isdecimal() or str(int(value)) != value:
                raise ValueError("Invalid exact stock value")
            values[sku] = int(value)
        return values
    quantities = stock(before["stock"])
    wanted = {sku: quantities[sku] - count for sku, count in (("NUT", 2), ("TAPE", 7), ("WIDGET", 3))}
    if min(wanted.values()) < 0 or stock(after["stock"]) != wanted:
        raise ValueError("Stock was not decremented exactly once")
    old = before["ledger"]
    ledger = after["ledger"]
    new = [row for row in ledger if row[0] == "B06"]
    if any(row[0] == "B06" for row in old) or len(ledger) != len(old) + 1 or [r for r in ledger if r[0] != "B06"] != old or len(new) != 1:
        raise ValueError("Prior ledger changed or concurrent close has no unique new intent")
    batch, payload, receipt, queue_id = new[0]
    if payload != expected(batch) or not isinstance(receipt, str) or not receipt.isascii() or not receipt.isdecimal() or str(int(receipt)) != receipt or int(receipt) <= 0:
        raise ValueError("Concurrent report body or receipt is invalid")
    old_files = before["spool"]
    files = after["spool"]
    fresh = [row for row in files if row[0] == receipt]
    if len(files) != len(old_files) + 1 or [r for r in files if r[0] != receipt] != old_files or len(fresh) != 1:
        raise ValueError("Concurrent report duplicated or prior spool changed")
    row = fresh[0]
    if len(row) != 11 or row[1] != "ORDCLOSE" or row[2] != str(uid) or row[4] not in numbers or not row[5] or row[6] != "ORDDEMO/ORDOUT" or row[7] != queue_id:
        raise ValueError("Concurrent receipt lost its authenticated producer or queue identity")
    if row[8] not in {"Ready", "Held", "Delivered"} or row[9] != str(len(payload.encode())) or row[10] != hashlib.sha256(payload.encode()).hexdigest():
        raise ValueError("Concurrent report state, length or digest is invalid")
    if after["control"] != ("B06:" + receipt).ljust(64):
        raise ValueError("Concurrent advisory control does not point to the retained receipt")
    return receipt


def blocked_workers(rows, workers, blocker):
    """Both exact backends must wait along a closed lock graph to our blocker."""
    def pid(value):
        return isinstance(value, str) and value.isascii() and value.isdecimal() and str(int(value)) == value and int(value) > 0
    if len(workers) != 2 or len(set(workers)) != 2 or any(not pid(p) for p in [*workers, blocker]) or blocker in workers:
        return False
    if len(rows) != 2:
        return False
    graph = {}
    for row in rows:
        if len(row) != 2 or row[0] not in workers or row[0] in graph or not isinstance(row[1], str):
            return False
        targets = row[1].split(',')
        if not targets or any(not pid(p) or p not in {*workers, blocker} or p == row[0] for p in targets):
            return False
        graph[row[0]] = targets
    def reaches(node, seen):
        if node == blocker:
            return True
        if node in seen or node not in graph:
            return False
        return all(reaches(p, seen | {node}) for p in graph[node])
    return set(graph) == set(workers) and all(reaches(p, set()) for p in workers)
