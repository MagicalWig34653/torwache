/** A button at work: the thread runs, then a tick is written or the frame tears. */
export class Work {
  state = $state<'' | 'busy' | 'done' | 'fail'>('');
  #timer = 0;

  /** For the next thing the same button stands for. */
  reset() {
    clearTimeout(this.#timer);
    this.state = '';
  }

  /** The result of `run`; what it throws is passed on. */
  async run<T>(run: () => Promise<T>): Promise<T> {
    clearTimeout(this.#timer);
    this.state = 'busy';
    try {
      const result = await run();
      this.#end('done');
      return result;
    } catch (e) {
      this.#end('fail');
      throw e;
    }
  }

  #end(state: 'done' | 'fail') {
    this.state = state;
    this.#timer = window.setTimeout(() => (this.state = ''), 1700);
  }
}
