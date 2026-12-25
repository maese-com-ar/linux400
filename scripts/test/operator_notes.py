"""Write an operator draft using a small public subset of a checked candidate."""

import re
from pathlib import Path

GUIDE = Path(__file__).resolve().parents[2] / "docs/plan/gates/entrega-operador.md"


def token(value, pattern):
    if not re.fullmatch(pattern, value):
        raise ValueError("Unexpected field for operator notes")
    return f"`{value}`"


def draft(review, review_sha256):
    # Do not interpolate free text, logs, participant codes or private paths.
    candidate = review["candidate"]
    version = token(candidate["version"], r"[A-Za-z0-9][A-Za-z0-9._+-]{0,127}")
    commit = token(candidate["source_commit"], r"[a-f0-9]{40}")
    digest = token(f"L400-REVIEW-SHA256 {review_sha256}", r"L400-REVIEW-SHA256 [a-f0-9]{64}")
    missing = ", ".join(token(item, r"(?:full/|degraded/)?[A-Za-z0-9-]{1,64}") for item in review["pending"])
    lines = ["## Datos comprobados del candidato", "",
             f"Versión {version} del commit {commit}.",
             "Huella del informe de verificación", "", digest, "",
             "Estos datos corresponden al laboratorio. La aceptación y la publicación",
             "requieren una decisión de los responsables.", "",
             "### Pendientes del informe", "", missing or "El informe no registra controles pendientes.", ""]
    if audit := review.get("dependency_audit"):
        pin = token(audit["sha256"], r"[a-f0-9]{64}")
        checked = token(audit["checked_at"], r"[0-9T:.+-]{19,40}")
        rust = token(audit["rust"], r"[0-9]+\.[0-9]+\.[0-9]+")
        lines.extend(["### Dependencias verificadas", "",
                      f"Consulta de versiones del {checked}. SHA-256 del informe {pin}.",
                      f"Rust {rust}, {int(audit['direct'])} crates directos y {int(audit['locks'])} archivos de bloqueo.",
                      f"Se cotejaron {int(audit['registry'])} versiones del registro. "
                      f"Versiones pendientes de adaptación {len(audit['requires_adaptation'])}.", ""])
    licenses = {}
    for profile in ("full", "degraded"):
        record = review["profiles"][profile]
        pin = token(candidate["media_sha256"][profile], r"[a-f0-9]{64}")
        lines.extend([f"### Perfil `{profile}`", "", f"La ISO tiene SHA-256 {pin}.", ""])
        if profile == "full":
            lines.append("Se verificaron BPF LSM, BTF, cgroups v2 y el catálogo ZFS.")
        elif record.get("application_snapshot"):
            lines.append("Se verificó la aplicación en contenedor y sobre el disco instalado sin BPF LSM.")
        else:
            lines.append("Falta el segundo ensayo de aplicación sobre el disco degradado.")
        components = record["components"]
        if components:
            counts = components["counts"]
            lines.append(f"El inventario registra {int(counts['cargo'])} paquetes Cargo, "
                         f"{int(counts['userspace'])} del sistema, {int(counts['kernel_inputs'])} del núcleo "
                         f"y {int(counts['builder'])} de construcción.")
            for component in components["licenses_to_review"]:
                key = token(component, r"[a-z_]+/[A-Za-z0-9_+.~-]+@[A-Za-z0-9_+.~-]+")
                licenses.setdefault(key, []).append(profile)
        if upgrade := record.get("upgrade"):
            old = token(upgrade["source_commit"], r"[a-f0-9]{40}")
            source = token(upgrade["iso_sha256"], r"[a-f0-9]{64}")
            lines.extend(["", f"Se ensayaron la actualización y la vuelta al commit {old}.",
                          f"La ISO de partida tiene SHA-256 {source}."])
        if load := record.get("load"):
            lines.extend(["", f"El ensayo solicitó {int(record['requested_seconds'])} s de carga mixta "
                          f"y registró {int(load['transactions'])} transacciones.",
                          "Los tiempos p95 locales se expresan en milisegundos.", "",
                          "| Eco 80 | Eco 132 | Navegación 80 | Navegación 132 | Consulta | Listado |",
                          "| --- | --- | --- | --- | --- | --- |"])
            metrics = ("echo80", "echo132", "navigation80", "navigation132", "indexed", "listing")
            lines.append("| " + " | ".join(f"{load['p95_ms'][k]:.6f}" for k in metrics) + " |")
        if recovery := record.get("disaster"):
            lines.extend(["", "En la recuperación de 10 GiB se midieron "
                          f"{int(recovery['rpo_us']) / 10**6:.6f} s de RPO "
                          f"y {int(recovery['rto_ns']) / 10**9:.9f} s de RTO."])
        lines.append("")
    if licenses:
        lines.extend(["### Declaraciones de licencia pendientes", "",
                      "| Componente | Perfiles |", "| --- | --- |"])
        for name, profiles in sorted(licenses.items()):
            lines.append(f"| {name} | {', '.join(profiles)} |")
        lines.append("")
    guide = GUIDE.read_text(encoding="utf-8")
    mark = "| Dato de versión | Registro del responsable |"
    if guide.count(mark) != 1:
        raise ValueError("Missing operator guide table")
    return guide.replace(mark, "\n".join(lines + ["## Decisiones del responsable", "", mark]))
