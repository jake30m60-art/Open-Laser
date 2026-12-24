// The simulation on the Run page: the open job played there as the machine
// will run it, in the machine's own time, without moving it.
import { server } from '../stores/server.svelte';

class Simulation {
  /** Whether the Run page shows it in place of the machine. */
  open = $state(false);
  playing = $state(false);
  /** How much of the program has been played, in seconds of machine time. */
  time = $state(0);
  /** How many times faster than the machine it plays. */
  speed = $state(1);

  /** Whether the machine moves, or holds a program it will go on with: its
   *  controls come first then. */
  get engaged(): boolean {
    const machine = server.doc?.machine, operation = machine?.operation?.kind;
    return ['running', 'finishing', 'held'].includes(machine?.program?.state ?? '')
      || !!operation && operation !== 'parameters' && operation !== 'mode_switch';
  }

  /** Whether there is something to play, and time for it. */
  get possible(): boolean { return !!server.doc?.draft?.preview && !this.engaged; }

  /** Plays the job from its start. */
  show(): void {
    this.time = 0;
    this.playing = true;
    this.open = true;
  }

  /** Gives the page back to the machine. */
  close(): void {
    this.open = false;
    this.playing = false;
  }
}

export const simulation = new Simulation();
