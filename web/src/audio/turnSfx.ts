const QUARTER_TURN_CLIPS = ['turn1.wav', 'turn2.wav', 'turn3.wav', 'turn4.wav', 'turn5.wav'];
const HALF_TURN_CLIPS = ['turn-half1.wav', 'turn-half2.wav', 'turn-half3.wav', 'turn-half4.wav'];

/**
 * Plays a random turn sound per move, never repeating the previous clip.
 *
 * Clips live under `/sfx/` and are optional: a missing or unfetchable file is
 * swallowed rather than thrown, so the rest of the app works with no audio
 * assets present (the original project's clips aren't ours to redistribute).
 */
export class TurnSfx {
    private context: AudioContext | null = null;
    private readonly quarterTurnBuffers: AudioBuffer[] = [];
    private readonly halfTurnBuffers: AudioBuffer[] = [];
    private lastIndex = -1;
    private ready: Promise<void> | null = null;

    /** Call from a user gesture handler; browsers refuse to start audio otherwise. */
    async unlock(): Promise<void> {
        if (typeof AudioContext === 'undefined') return;
        if (!this.context) this.context = new AudioContext();
        if (this.context.state === 'suspended') await this.context.resume();
        this.ready ??= this.loadClips(this.context);
        await this.ready;
    }

    playQuarterTurn(): void {
        this.play(this.quarterTurnBuffers);
    }

    playHalfTurn(): void {
        this.play(this.halfTurnBuffers);
    }

    private play(buffers: AudioBuffer[]): void {
        if (!this.context || buffers.length === 0) return;

        let index = Math.floor(Math.random() * buffers.length);
        if (buffers.length > 1 && index === this.lastIndex) {
            index = (index + 1) % buffers.length;
        }
        this.lastIndex = index;

        const source = this.context.createBufferSource();
        source.buffer = buffers[index];
        source.playbackRate.value = 0.9 + Math.random() * 0.2;

        const gain = this.context.createGain();
        gain.gain.value = 0.7 + Math.random() * 0.3;

        source.connect(gain).connect(this.context.destination);
        source.start();
    }

    private async loadClips(context: AudioContext): Promise<void> {
        await Promise.all([
            this.loadInto(context, QUARTER_TURN_CLIPS, this.quarterTurnBuffers),
            this.loadInto(context, HALF_TURN_CLIPS, this.halfTurnBuffers),
        ]);
    }

    private async loadInto(context: AudioContext, files: string[], out: AudioBuffer[]): Promise<void> {
        const results = await Promise.allSettled(
            files.map(async (file) => {
                const response = await fetch(`/sfx/${file}`);
                if (!response.ok) throw new Error(`missing sfx clip: ${file}`);
                return context.decodeAudioData(await response.arrayBuffer());
            }),
        );
        for (const result of results) {
            if (result.status === 'fulfilled') out.push(result.value);
        }
    }
}
