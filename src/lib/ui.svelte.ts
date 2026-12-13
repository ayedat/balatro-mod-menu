// Small bits of shell UI state that live outside the page (so Settings can open them).

const WELCOME_KEY = "bmm.welcomeDone";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // storage can be off; the guide just shows again next time
  }
}

class Ui {
  welcomeOpen = $state(false);
  shortcutsOpen = $state(false);
  /** Set by the crash helper: show the Installed tab with the health check open. */
  healthRequested = $state(false);

  requestHealthCheck() {
    this.healthRequested = true;
  }

  get welcomeDone(): boolean {
    return !!read(WELCOME_KEY);
  }

  openWelcome() {
    this.shortcutsOpen = false;
    this.welcomeOpen = true;
  }

  closeWelcome() {
    write(WELCOME_KEY, "1");
    this.welcomeOpen = false;
  }

  /** Mark the guide as seen without showing it (people who already had a working setup). */
  markWelcomeDone() {
    write(WELCOME_KEY, "1");
  }

  toggleShortcuts(open = !this.shortcutsOpen) {
    this.shortcutsOpen = open;
  }
}

export const ui = new Ui();
