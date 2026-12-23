/** Loads once and on demand; while reloading the old content stays. */
export class Load<T> {
  data = $state<T | null>(null);
  error = $state('');
  loading = $state(false);
  #run: () => Promise<T>;
  #latest = 0;

  constructor(run: () => Promise<T>) {
    this.#run = run;
  }

  async reload() {
    const mine = ++this.#latest;
    this.loading = true;
    try {
      const data = await this.#run();
      if (mine !== this.#latest) return;
      this.data = data;
      this.error = '';
    } catch (e) {
      if (mine === this.#latest) this.error = (e as Error).message;
    } finally {
      if (mine === this.#latest) this.loading = false;
    }
  }
}
