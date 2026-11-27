export class ComposerImageRead {
  private key: number | null = null;

  set(key: number, pending: boolean): void {
    if (pending) {
      this.key = key;
    } else if (this.key === key) {
      this.key = null;
    }
  }

  pending(key: number | undefined): boolean {
    return this.key === key;
  }

  async flush(key: number | undefined, save: () => Promise<boolean>): Promise<boolean> {
    return !this.pending(key) && (await save()) && !this.pending(key);
  }
}
