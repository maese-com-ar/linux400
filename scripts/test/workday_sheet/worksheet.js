"use strict";

const setup = /*FORM*/;
const candidate = setup.blank.candidate;
const profiles = Object.keys(candidate.media_sha256).sort();
const roles = {operacion: "Operación", seguridad: "Seguridad", programacion: "Programación"};
const titles = {
  A01: "Instalación y acceso", A02: "Usuarios y grupos",
  A03: "Edición y compilación", A04: "Pedidos simultáneos",
  A05: "Colas y trabajos", A06: "Mensajes y datos", A07: "Informes",
  A08: "Autoridades", A09: "Respaldo y restauración", A10: "Mantenimiento",
  A11: "Operación del sistema", "A05-bloqueo": "Trabajo bloqueado",
  "A08-denegacion": "Acceso revocado", "A06-error": "Error de aplicación",
  "A09-perdida": "Pérdida del equipo", "A10-corte": "Corte durante el PTF"
};
const questions = {
  steps: "Pasos", seconds: "Segundos", built_in_help: "Consultas de ayuda",
  unexpected_steps: "Pasos inesperados", errors: "Errores",
  completed: "¿Terminó el recorrido?", developer_help: "¿Recibió ayuda del desarrollador?",
  shell: "¿Usó una shell?", recognized: "¿Reconoció los conceptos y teclas?"
};
const byId = id => document.getElementById(id);
const element = (tag, text, className) => {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
};
const label = (text, input) => {
  const node = element("label", text);
  node.append(input);
  return node;
};
const observations = profile => record.observations.filter(row => row.profile === profile);
const validCode = code => typeof code === "string" && /^P[0-9]{3,6}$/.test(code);
const minimum = key => ["steps", "seconds"].includes(key) ? 1 : 0;
const validCount = (key, value) => Number.isSafeInteger(value) && value >= minimum(key);
const isFlag = value => typeof value === "boolean";
const ready = person => validCode(person.code) && person.independent === true &&
  person.experienced === true && person.roles.length > 0;
const eligible = (row, person) => ready(person) && person.roles.includes(setup.roles[row.task]);
const complete = row => row.code !== null &&
  record.participants.some(person => person.code === row.code && eligible(row, person)) &&
  setup.flags.every(key => isFlag(row[key])) &&
  setup.counts.every(key => validCount(key, row[key])) && row.unexpected_steps <= row.steps;
let record = structuredClone(setup.blank);
let section = "team";
const positions = {degraded: 0, full: 0};
let dirty = false;

function sameKeys(object, model) {
  return object !== null && typeof object === "object" && !Array.isArray(object) &&
    Object.keys(object).length === Object.keys(model).length &&
    Object.keys(model).every(key => Object.hasOwn(object, key));
}

// A draft can contain unanswered questions. Never import observations for a
// different pair, rearrange their identities or assign evidence in this tool.
function validateDraft(data) {
  const check = ok => { if (!ok) throw new Error("Datos del borrador inválidos."); };
  check(sameKeys(data, setup.blank) && data.format === setup.blank.format);
  const id = data.candidate;
  check(sameKeys(id, candidate) && id.source_commit === candidate.source_commit &&
    id.version === candidate.version && sameKeys(id.media_sha256, candidate.media_sha256) &&
    profiles.every(p => id.media_sha256[p] === candidate.media_sha256[p]));
  check(Array.isArray(data.participants) && data.participants.length >= 3);
  const people = new Map();
  for (const person of data.participants) {
    check(sameKeys(person, setup.blank.participants[0]));
    check([person.experienced, person.independent].every(value => value === null || isFlag(value)));
    check(Array.isArray(person.roles) && new Set(person.roles).size === person.roles.length &&
      person.roles.every(role => typeof role === "string" && Object.hasOwn(roles, role)));
    if (person.code !== null) {
      check(validCode(person.code) && !people.has(person.code));
      people.set(person.code, person);
    }
  }
  check(Array.isArray(data.observations) && data.observations.length === setup.blank.observations.length);
  data.observations.forEach((row, i) => {
    const model = setup.blank.observations[i];
    check(sameKeys(row, model) && row.profile === model.profile && row.task === model.task);
    check(row.evidence_sha256 === null);
    check(row.code === null || (people.has(row.code) && eligible(row, people.get(row.code))));
    check(setup.flags.every(key => row[key] === null || isFlag(row[key])));
    check(setup.counts.every(key => row[key] === null || validCount(key, row[key])));
    check(row.steps === null || row.unexpected_steps === null || row.unexpected_steps <= row.steps);
  });
}

function canExport() {
  return record.participants.every(ready) && record.observations.every(complete) &&
    profiles.every(p => new Set(observations(p).map(row => row.code)).size >= 3);
}

function status() {
  const count = record.observations.filter(complete).length;
  byId("total").textContent = count + " de " + record.observations.length + " documentados";
  byId("progress").value = count;
  for (const p of profiles) {
    const rows = observations(p);
    byId(p).querySelector("span").textContent = rows.filter(complete).length + "/" + rows.length;
  }
  const n = record.participants.filter(ready).length;
  byId("readiness").textContent = n + " de " + record.participants.length + " participantes habilitados.";
  byId("export").disabled = !canExport();
  if (section !== "team") {
    observations(section).forEach((row, i) => {
      const done = complete(row);
      const item = byId("list").children[i];
      const title = row.task + " · " + titles[row.task];
      item.lastChild.textContent = done ? "✓" : "";
      item.setAttribute("aria-label", title + (done ? ", documentado" : ", pendiente"));
      byId("compact").options[i].text = (done ? "✓ " : "") + title;
    });
  }
  if (count === record.observations.length && !canExport())
    byId("notice").textContent = "Verificá todos los participantes y al menos tres responsables distintos por perfil.";
}

function changed() {
  dirty = true;
  byId("notice").textContent = "";
  status();
}

function question(row, key, text, locked = false) {
  const input = element("select");
  input.add(new Option("Elegir…", ""));
  input.add(new Option("Sí", "true"));
  input.add(new Option("No", "false"));
  input.value = row[key] === null ? "" : String(row[key]);
  input.disabled = locked;
  input.onchange = () => {
    row[key] = input.value === "" ? null : input.value === "true";
    changed();
  };
  return label(text, input);
}

function roster() {
  const list = byId("roster");
  list.replaceChildren();
  record.participants.forEach((person, i) => {
    const used = person.code !== null && record.observations.some(row => row.code === person.code);
    const group = element("fieldset");
    group.append(element("legend", "Participante " + (i + 1) + (used ? " · Con recorridos asignados" : "")));
    const code = element("input");
    code.type = "text";
    code.autocomplete = "off";
    code.placeholder = "P" + String(i + 1).padStart(3, "0");
    code.pattern = "P[0-9]{3,6}";
    code.maxLength = 7;
    code.value = person.code ?? "";
    code.disabled = used;
    code.oninput = () => {
      person.code = code.value || null;
      changed();
      checkFields();
    };
    const block = element("div", undefined, "role-block");
    const choices = element("div", undefined, "roles");
    for (const [role, name] of Object.entries(roles)) {
      const check = element("input");
      check.type = "checkbox";
      check.checked = person.roles.includes(role);
      check.disabled = used;
      check.onchange = () => {
        person.roles = check.checked ? [...person.roles, role] : person.roles.filter(v => v !== role);
        changed();
      };
      const choice = element("label");
      choice.append(check, name);
      choices.append(choice);
    }
    block.append(element("strong", "Roles"), choices);
    const remove = element("button", "Quitar");
    remove.disabled = used || record.participants.length === 3;
    remove.onclick = () => {
      record.participants.splice(i, 1);
      roster();
      changed();
    };
    group.append(label("Código", code), block, question(person, "experienced", "¿Tiene experiencia?", used),
      question(person, "independent", "¿Es independiente?", used), remove);
    list.append(group);
  });
}

function checkFields() {
  const codes = record.participants.map(person => person.code);
  byId("roster").querySelectorAll("input[type=text]").forEach((input, i) => {
    const code = codes[i];
    const duplicate = code !== null && codes.indexOf(code) !== codes.lastIndexOf(code);
    input.setCustomValidity(duplicate ? "Este código ya está asignado." :
      code !== null && !validCode(code) ? "Usá P y entre tres y seis dígitos." : "");
  });
  return document.querySelector("input:invalid");
}

function entry() {
  const rows = observations(section);
  const i = positions[section];
  const row = rows[i];
  byId("compact").replaceChildren();
  byId("list").replaceChildren();
  rows.forEach((item, index) => {
    const button = element("button");
    button.append(element("span", item.task.slice(0, 3), "index"), titles[item.task], element("span"));
    button.onclick = () => show(section, index);
    if (index === i) button.setAttribute("aria-current", "step");
    byId("list").append(button);
    byId("compact").add(new Option(item.task, index));
  });
  byId("compact").value = String(i);
  byId("position").textContent = section + " · " + (i + 1) + " de " + rows.length;
  byId("role").textContent = roles[setup.roles[row.task]];
  byId("name").textContent = row.task + " · " + titles[row.task];
  byId("direction").textContent = setup.directions[row.task];
  byId("filename").textContent = section + "-" + row.task;
  const select = byId("operator");
  select.replaceChildren(new Option("Sin asignar", ""));
  for (const person of record.participants) {
    if (eligible(row, person)) select.add(new Option(person.code, person.code));
  }
  select.value = row.code ?? "";
  byId("missing").hidden = select.length > 1;
  select.onchange = () => {
    row.code = select.value || null;
    changed();
  };
  const numbers = {};
  byId("numbers").replaceChildren();
  for (const key of setup.counts) {
    const input = element("input");
    input.type = "number";
    input.inputMode = "numeric";
    input.min = minimum(key);
    input.max = Number.MAX_SAFE_INTEGER;
    input.step = 1;
    input.value = row[key] ?? "";
    input.oninput = () => {
      row[key] = input.value === "" ? null : input.valueAsNumber;
      numbers.unexpected_steps.max = row.steps ?? Number.MAX_SAFE_INTEGER;
      changed();
    };
    numbers[key] = input;
    byId("numbers").append(label(questions[key], input));
  }
  numbers.unexpected_steps.max = row.steps ?? Number.MAX_SAFE_INTEGER;
  byId("answers").replaceChildren(...setup.flags.map(key => question(row, key, questions[key])));
  byId("back").onclick = () => i ? show(section, i - 1) :
    section === "full" ? show("degraded", rows.length - 1) : show("team");
  const last = i + 1 === rows.length;
  byId("next").textContent = !last ? "Siguiente →" : section === "full" ? "Revisar equipo" : "Ir a Full →";
  byId("next").onclick = () => !last ? show(section, i + 1) :
    section === "degraded" ? show("full", 0) : show("team");
}

function valid() {
  const invalid = checkFields();
  if (invalid) invalid.reportValidity();
  return !invalid;
}

function show(target, index = positions[target], focusTarget = true) {
  if (!valid()) {
    if (section !== "team") byId("compact").value = String(positions[section]);
    return;
  }
  section = target;
  byId("notice").textContent = "";
  for (const tab of ["team", ...profiles]) {
    if (section === tab) byId(tab).setAttribute("aria-current", "page");
    else byId(tab).removeAttribute("aria-current");
  }
  byId("people").hidden = section !== "team";
  byId("tasks").hidden = section === "team";
  if (section === "team") {
    byId("numbers").replaceChildren();
    roster();
  } else {
    positions[section] = index;
    entry();
  }
  status();
  if (!focusTarget) return;
  const focus = byId(section === "team" ? "team" : "name");
  focus.focus({preventScroll: true});
  if (focus.getBoundingClientRect().top < 0) document.querySelector("nav").scrollIntoView();
}

function save(final) {
  if (!valid() || (final && !canExport())) return;
  validateDraft(record);
  const blob = new Blob([JSON.stringify(record, null, 2) + "\n"], {type: "application/json"});
  if (blob.size > 1024 * 1024) {
    byId("notice").textContent = "El registro supera 1 MiB. Revisá la lista de participantes.";
    return;
  }
  const link = element("a");
  link.href = URL.createObjectURL(blob);
  link.download = (final ? "jornada-" : "borrador-") + candidate.source_commit.slice(0, 12) + ".json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  dirty = false;
  byId("notice").textContent = "Se solicitó la descarga. Comprobá el archivo antes de cerrar la planilla.";
}

byId("open").onclick = () => byId("file").click();
byId("file").onchange = async event => {
  const file = event.target.files[0];
  event.target.value = "";
  if (!file) return;
  let draft;
  try {
    if (file.size > 1024 * 1024) throw new Error();
    const text = await file.text();
    draft = JSON.parse(text);
    validateDraft(draft);
    // The generated format contains no spaces inside strings. Round-tripping
    // rejects duplicate keys and numbers rounded by the JSON parser.
    if (text.replace(/[ \r\n\t]/g, "") !== JSON.stringify(draft)) throw new Error();
  } catch {
    byId("notice").textContent = "Borrador inválido o de otras imágenes. Se conservan los datos actuales.";
    return;
  }
  if (dirty && !confirm("¿Reemplazar los cambios sin guardar por este borrador?")) return;
  record = draft;
  dirty = false;
  byId("roster").replaceChildren();
  byId("numbers").replaceChildren();
  for (const p of profiles) positions[p] = 0;
  show("team");
  byId("notice").textContent = "Borrador cargado.";
};

byId("save").onclick = () => save(false);
byId("export").onclick = () => save(true);
byId("add").onclick = () => {
  if (!valid()) return;
  record.participants.push({code: null, roles: [], experienced: null, independent: null});
  roster();
  changed();
  byId("roster").lastChild.querySelector("input").focus();
};
byId("begin").onclick = () => show("degraded");
byId("compact").onchange = event => show(section, Number(event.target.value));
for (const tab of ["team", ...profiles]) byId(tab).onclick = () => show(tab);
byId("version").textContent = "Versión " + candidate.version + " · Ver huellas";
for (const [name, hash] of Object.entries({"Fuente": candidate.source_commit, ...candidate.media_sha256}))
  byId("media").append(element("dt", name), element("dd", hash));
window.addEventListener("beforeunload", event => {
  if (!dirty) return;
  event.preventDefault();
  event.returnValue = true;
});
show("team", 0, false);
