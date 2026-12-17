// English and Spanish UI text. Every key must exist in both (see i18n.test.ts).

export type Lang = "en" | "es";

const en = {
  ready: "Ready to receive",
  lookingTitle: "Looking for devices…",
  lookingBody: "Open Zenfy on the other device. Both must be on the same Wi-Fi.",
  showAddress: "Show my address",
  hideAddress: "Hide my address",
  myAddress: "Other devices can reach this one at",
  tapToSend: "Click a device to send, or drop files on it.",
  sendTo: "Send to {name}",
  files: "Files",
  folder: "Folder",
  text: "Text",
  textPlaceholder: "Type or paste text",
  send: "Send",
  close: "Close",
  offerTitle: "{name} wants to send you {items}",
  offerTotal: "{size} in total",
  unverified: "This device isn't verified yet. Only accept if you expect it.",
  refusedPath: "Skipped: unsafe name",
  accept: "Accept",
  decline: "Decline",
  pairTitle: "Do these codes match?",
  pairBody: "Check that {name} shows the same code.",
  pairChanged:
    "{name} has a new security key. If Zenfy wasn't reinstalled on it, someone may be pretending to be it. Don't continue.",
  match: "They match",
  noMatch: "They don't match",
  paired: "{name} is now trusted.",
  transfers: "Transfers",
  sendingTo: "To {name}",
  receivingFrom: "From {name}",
  waiting: "Waiting for {name} to accept…",
  sent: "Sent.",
  received: "Received.",
  someFailed: "{count} item(s) failed.",
  left: "{time} left",
  cancel: "Cancel",
  dismiss: "Dismiss",
  openFolder: "Show in folder",
  textFrom: "Text from {name}",
  copy: "Copy",
  copied: "Copied",
  "fail.declined": "{name} declined.",
  "fail.cancelled": "Cancelled.",
  "fail.pairingFailed": "The codes didn't match, so nothing was sent.",
  "fail.unreachable": "Can't reach {name}. Check that both devices are on the same Wi-Fi.",
  "fail.identityMismatch": "That device isn't who it says it is. Nothing was sent.",
  "fail.incompatible": "{name} runs a different Zenfy version. Update both apps.",
  "fail.other": "Something went wrong. Try again.",
  "items.one": "{n} item",
  "items.other": "{n} items",
  someone: "A device",
};

export type Key = keyof typeof en;

const es: Record<Key, string> = {
  ready: "Listo para recibir",
  lookingTitle: "Buscando dispositivos…",
  lookingBody: "Abre Zenfy en el otro dispositivo. Ambos deben estar en la misma Wi-Fi.",
  showAddress: "Mostrar mi dirección",
  hideAddress: "Ocultar mi dirección",
  myAddress: "Otros dispositivos pueden llegar a este en",
  tapToSend: "Haz clic en un dispositivo para enviar, o suelta archivos sobre él.",
  sendTo: "Enviar a {name}",
  files: "Archivos",
  folder: "Carpeta",
  text: "Texto",
  textPlaceholder: "Escribe o pega texto",
  send: "Enviar",
  close: "Cerrar",
  offerTitle: "{name} quiere enviarte {items}",
  offerTotal: "{size} en total",
  unverified: "Este dispositivo aún no está verificado. Acepta solo si lo esperabas.",
  refusedPath: "Omitido: nombre no seguro",
  accept: "Aceptar",
  decline: "Rechazar",
  pairTitle: "¿Coinciden estos códigos?",
  pairBody: "Comprueba que {name} muestre el mismo código.",
  pairChanged:
    "{name} tiene una clave de seguridad nueva. Si no se reinstaló Zenfy en él, alguien podría estar haciéndose pasar por él. No continúes.",
  match: "Coinciden",
  noMatch: "No coinciden",
  paired: "{name} ahora es de confianza.",
  transfers: "Transferencias",
  sendingTo: "Para {name}",
  receivingFrom: "De {name}",
  waiting: "Esperando a que {name} acepte…",
  sent: "Enviado.",
  received: "Recibido.",
  someFailed: "{count} elemento(s) fallaron.",
  left: "quedan {time}",
  cancel: "Cancelar",
  dismiss: "Descartar",
  openFolder: "Mostrar en carpeta",
  textFrom: "Texto de {name}",
  copy: "Copiar",
  copied: "Copiado",
  "fail.declined": "{name} rechazó el envío.",
  "fail.cancelled": "Cancelado.",
  "fail.pairingFailed": "Los códigos no coincidieron, así que no se envió nada.",
  "fail.unreachable": "No se puede contactar a {name}. Comprueba que ambos estén en la misma Wi-Fi.",
  "fail.identityMismatch": "Ese dispositivo no es quien dice ser. No se envió nada.",
  "fail.incompatible": "{name} usa otra versión de Zenfy. Actualiza ambas apps.",
  "fail.other": "Algo salió mal. Inténtalo de nuevo.",
  "items.one": "{n} elemento",
  "items.other": "{n} elementos",
  someone: "Un dispositivo",
};

export const dictionaries: Record<Lang, Record<Key, string>> = { en, es };

export function detectLang(languages: readonly string[]): Lang {
  for (const l of languages) {
    const base = l.toLowerCase().split("-")[0];
    if (base === "es") return "es";
    if (base === "en") return "en";
  }
  return "en";
}

export function translate(
  lang: Lang,
  key: Key,
  vars: Record<string, string | number> = {},
): string {
  const text = dictionaries[lang][key];
  return text.replace(/\{(\w+)\}/g, (m, name: string) =>
    name in vars ? String(vars[name]) : m,
  );
}

export function itemsLabel(lang: Lang, n: number): string {
  return translate(lang, n === 1 ? "items.one" : "items.other", { n });
}
