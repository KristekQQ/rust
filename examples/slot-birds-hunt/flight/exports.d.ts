/** Raw exports of flight/lib.rs. Buffer pointers are byte offsets into memory. */
export interface FlightExports extends WebAssembly.Exports {
    memory: WebAssembly.Memory;
    frame(dt: number, x: number, y: number, z: number): number;
    rotor_angle(): number;
    glare_pose(x: number, y: number, z: number, dx: number, dy: number, dz: number, dt: number): number;
    bonus_pose(): number;
    shutter_pose(index: number): number;
    preview_bird(dx: number, dy: number, dz: number, pick: boolean): number;
    preview_nutrition(): number;
    preview_species_points(index: number): number;
    preview_base(index: number): number;
    preview_award(index: number, curved: boolean): number;
    preview_score(): number;
    preview_seconds(): number;
    preview_finish(): void;
    preview_haul_grams(): number;
    preview_haul_bonus(): number;
    preview_verdict(): number;
    preview_verdict_len(): number;
    preview_restart(): void;
    preview_begin_intro(): void;
    preview_intro_cue(): number;
    preview_handoff_progress(): number;
}
