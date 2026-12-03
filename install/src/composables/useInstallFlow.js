/** Install funnel state and API calls (controller). */

import { computed, onMounted, reactive, ref } from 'vue';

const DEFAULT_DB = {
  host: '127.0.0.1',
  port: 5432,
  user: 'rustashop',
  password: 'rustashop',
  name: 'rustashop',
};

export function useInstallFlow() {
  const step = ref(0);
  const status = ref(null);
  const error = ref('');
  const wipeConfirmed = ref(false);
  const result = ref(null);
  const busy = ref(false);
  const dbCheck = ref(null);
  const db = reactive({ ...DEFAULT_DB });

  const wipeRequired = computed(() => status.value?.wipe_required === true);
  const dbReady = computed(() => dbCheck.value?.success === true);

  function dbPayload() {
    return {
      db_host: String(db.host || '').trim(),
      db_port: Number(db.port) || 5432,
      db_user: String(db.user || '').trim(),
      db_password: String(db.password ?? ''),
      db_name: String(db.name || '').trim(),
    };
  }

  async function loadStatus() {
    try {
      const res = await fetch('/install/api/status');
      status.value = await res.json();
    } catch (err) {
      error.value = String(err);
    }
  }

  function goWelcome() {
    step.value = 0;
    error.value = '';
  }

  function goDatabase() {
    step.value = 1;
    error.value = '';
  }

  function goConfirm() {
    error.value = '';
    if (!dbReady.value) {
      error.value = 'Test the database connection before continuing.';
      return;
    }
    step.value = 2;
  }

  async function checkDb() {
    error.value = '';
    dbCheck.value = null;
    busy.value = true;
    try {
      const res = await fetch('/install/api/check-db', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(dbPayload()),
      });
      const body = await res.json();
      if (!res.ok) {
        dbCheck.value = {
          success: false,
          message: body.message || body.error || res.statusText,
        };
        return;
      }
      dbCheck.value = {
        success: body.success === true,
        message: body.message || (body.success ? 'ok' : 'connection failed'),
      };
      if (!dbCheck.value.success) {
        error.value = dbCheck.value.message;
      }
    } catch (err) {
      dbCheck.value = { success: false, message: String(err) };
      error.value = String(err);
    } finally {
      busy.value = false;
    }
  }

  async function complete() {
    error.value = '';
    if (!dbReady.value) {
      error.value = 'Test the database connection before finishing.';
      return;
    }
    if (wipeRequired.value && !wipeConfirmed.value) {
      error.value = 'Confirm the wipe checkbox to continue.';
      return;
    }
    busy.value = true;
    try {
      const res = await fetch('/install/api/complete', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          wipe_confirmed: wipeConfirmed.value,
          ...dbPayload(),
        }),
      });
      const body = await res.json();
      if (!res.ok) {
        error.value = body.message || body.error || res.statusText;
        return;
      }
      result.value = body;
      step.value = 3;
    } catch (err) {
      error.value = String(err);
    } finally {
      busy.value = false;
    }
  }

  onMounted(() => {
    void loadStatus();
  });

  return {
    step,
    status,
    error,
    wipeConfirmed,
    result,
    busy,
    db,
    dbCheck,
    wipeRequired,
    dbReady,
    goWelcome,
    goDatabase,
    goConfirm,
    checkDb,
    complete,
  };
}
