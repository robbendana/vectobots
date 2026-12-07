// Words for the emails, in English and Spanish. The Spanish needs a native read before launch.
const WORDS = {
  en: {
    reset_subject: "Reset your {product} password",
    reset_body:
      "Someone asked to reset the password of your {product} server.\n\n" +
      "If it was you, open this link within {minutes} minutes. It works once:\n{link}\n\n" +
      "If it was not you, do nothing. Your password stays the same.",
    code_subject: "Your {product} recovery email code",
    code_body:
      "Your code is {code}. Type it in your {product} setup to confirm this email address.\n" +
      "It works for about 10 minutes. If you did not ask for it, ignore this message.",
  },
  es: {
    reset_subject: "Restablece tu contraseña de {product}",
    reset_body:
      "Alguien pidió restablecer la contraseña de tu servidor {product}.\n\n" +
      "Si fuiste tú, abre este enlace en los próximos {minutes} minutos. Solo funciona una vez:\n{link}\n\n" +
      "Si no fuiste tú, no hagas nada. Tu contraseña sigue igual.",
    code_subject: "Tu código de correo de recuperación de {product}",
    code_body:
      "Tu código es {code}. Escríbelo en la configuración de {product} para confirmar este correo.\n" +
      "Sirve por unos 10 minutos. Si no lo pediste, ignora este mensaje.",
  },
};

export function t(lang, key, vars = {}) {
  const table = WORDS[lang] || WORDS.en;
  const s = table[key] ?? WORDS.en[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? ""));
}

export const pickLang = (v) => (v === "es" ? "es" : "en");
