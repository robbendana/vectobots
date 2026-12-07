// Settings and limits. Every limit can be overridden by a plain variable.
const num = (v, d) => {
  const n = Number(v);
  return Number.isFinite(n) && n > 0 ? n : d;
};

const isPlaceholder = (v) => !v || /^<.*>$/.test(String(v));

export function configFromEnv(env) {
  return {
    customerDomain: env.CUSTOMER_DOMAIN,
    zoneId: env.CF_ZONE_ID,
    setupOrigin: isPlaceholder(env.SETUP_PAGE_ORIGIN) ? "" : env.SETUP_PAGE_ORIGIN,
    productName: env.PRODUCT_NAME || "Bots",
    adminSecret: env.ADMIN_SECRET || "",
    signingSeed: env.RESET_SIGNING_KEY || "",
    mailFrom: env.MAIL_FROM,
    staleDays: num(env.STALE_DAYS, 90),
    maxReleasesPerRun: num(env.MAX_RELEASES_PER_RUN, 100),
    // Off until the app side binds reset and recovery to a per-server credential (see README).
    resetEmailEnabled: ["1", "true", "on"].includes(String(env.RESET_EMAIL_ENABLED || "").toLowerCase()),
    quarantineDays: num(env.QUARANTINE_DAYS, 30),
    limits: limitsFrom(env),
    resetMinutes: 30,
  };
}

export function limitsFrom(env = {}) {
  return {
    namePerIpPerDay: num(env.NAME_PER_IP_PER_DAY, 5),
    // Let's Encrypt allows 50 new certificates per domain per 7 days. Stay under.
    namePerNetPerDay: num(env.NAME_PER_NET_PER_DAY, 8),
    nameGlobalPerDay: num(env.NAME_GLOBAL_PER_DAY, 12),
    nameGlobalPerWeek: num(env.NAME_GLOBAL_PER_WEEK, 40),
    putPerNamePerHour: num(env.PUT_PER_NAME_PER_HOUR, 60),
    badSecretPerIpPerHour: num(env.BAD_SECRET_PER_IP_PER_HOUR, 20),
    adminFailPerIpPerHour: num(env.ADMIN_FAIL_PER_IP_PER_HOUR, 10),
    resetPerIpPerHour: num(env.RESET_PER_IP_PER_HOUR, 10),
    resetPerInstallPerHour: num(env.RESET_PER_INSTALL_PER_HOUR, 3),
    resetPerInstallPerDay: num(env.RESET_PER_INSTALL_PER_DAY, 10),
    recoveryStartPerInstallPerDay: num(env.RECOVERY_START_PER_INSTALL_PER_DAY, 3),
    recoveryStartPerIpPerHour: num(env.RECOVERY_START_PER_IP_PER_HOUR, 10),
    // The setup page may poll while the server installs (about every 3 seconds for 15 minutes).
    lookupPerIpPerHour: num(env.LOOKUP_PER_IP_PER_HOUR, 400),
    recoveryVerifyPerInstallPerHour: num(env.RECOVERY_VERIFY_PER_INSTALL_PER_HOUR, 10),
  };
}
