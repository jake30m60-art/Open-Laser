// The tools of the parametric sketcher as this program offers them: what a
// laser part needs, in our words, with symbols of our own. Each starts the
// sketcher's command of that name, just as its own buttons would.
import { t } from '../i18n/index';
import { CAD_ICONS as S } from './cad-icons';

export interface CadTool { command: string; label: string; icon: string; key?: string }
/** Tools of one kind share a button; it shows the one used last. */
export interface CadFamily { label: string; tools: CadTool[] }

export const DRAW = (): CadFamily[] => [
  { label: t('Line'), tools: [
    { command: 'sketch.line', label: t('Line'), key: 'L', icon: S.line },
    { command: 'sketch.line.midpoint', label: t('Line from its middle'), icon: S.line_mid },
  ] },
  { label: t('Rectangle'), tools: [
    { command: 'sketch.rectangle.two_point', label: t('Rectangle by two corners'), key: 'R', icon: S.rect },
    { command: 'sketch.rectangle.center', label: t('Rectangle from its center'), icon: S.rect_center },
    { command: 'sketch.rectangle.rounded', label: t('Rounded rectangle'), icon: S.rect_rounded },
    { command: 'sketch.rectangle.three_point', label: t('Slanted rectangle'), icon: S.rect3 },
  ] },
  { label: t('Circle'), tools: [
    { command: 'sketch.circle.center', label: t('Circle from its center'), key: 'C', icon: S.circle },
    { command: 'sketch.circle.two_point', label: t('Circle by two points'), icon: S.circle2 },
    { command: 'sketch.circle.three_point', label: t('Circle by three points'), icon: S.circle3 },
    { command: 'sketch.circle.two_tangent', label: t('Circle between two lines'), icon: S.circle_tt },
    { command: 'sketch.circle.three_tangent', label: t('Circle between three lines'), icon: S.circle_ttt },
  ] },
  { label: t('Arc'), tools: [
    { command: 'sketch.arc.three_point', label: t('Arc by three points'), icon: S.arc3 },
    { command: 'sketch.arc.center_point', label: t('Arc around a center'), icon: S.arc_center },
    { command: 'sketch.arc.tangent', label: t('Arc going on from a line'), icon: S.arc_tangent },
  ] },
  { label: t('Slot'), tools: [
    { command: 'sketch.slot.center_to_center', label: t('Slot by its two centers'), icon: S.slot },
    { command: 'sketch.slot.overall', label: t('Slot by its length'), icon: S.slot_overall },
    { command: 'sketch.slot.center_point', label: t('Slot from its middle'), icon: S.slot_center },
    { command: 'sketch.slot.arc_three_point', label: t('Bent slot'), icon: S.arc_slot },
  ] },
  { label: t('Polygon'), tools: [
    { command: 'sketch.polygon.circumscribed', label: t('Polygon by its width across flats'), icon: S.polygon_circumscribed },
    { command: 'sketch.polygon.inscribed', label: t('Polygon by its corners'), icon: S.polygon },
    { command: 'sketch.polygon.edge', label: t('Polygon by one side'), icon: S.polygon_edge },
  ] },
  { label: t('Curve'), tools: [
    { command: 'sketch.spline.fit_point', label: t('Curve through points'), icon: S.spline },
    { command: 'sketch.spline.control_point', label: t('Curve pulled by points'), icon: S.spline_cv },
    { command: 'sketch.ellipse', label: t('Ellipse'), icon: S.ellipse },
  ] },
  { label: t('Guide line'), tools: [
    { command: 'sketch.construction_line', label: t('Guide line'), icon: S.construction_line },
    { command: 'sketch.centerline', label: t('Center line'), icon: S.centerline },
    { command: 'sketch.point', label: t('Point'), icon: S.point },
  ] },
];

export const CHANGE = (): CadFamily[] => [
  { label: t('Trim'), tools: [
    { command: 'sketch.trim', label: t('Trim'), key: 'T', icon: S.trim },
    { command: 'sketch.extend', label: t('Extend'), icon: S.extend },
    { command: 'sketch.break', label: t('Split'), icon: S.break },
  ] },
  { label: t('Fillet'), tools: [
    { command: 'sketch.fillet', label: t('Fillet'), icon: S.sketch_fillet },
    { command: 'sketch.chamfer.equal_distance', label: t('Chamfer'), icon: S.sketch_chamfer },
    { command: 'sketch.chamfer.two_distance', label: t('Chamfer with two lengths'), icon: S.sketch_chamfer_two_distances },
  ] },
  { label: t('Offset'), tools: [
    { command: 'sketch.offset', label: t('Offset'), key: 'O', icon: S.offset },
  ] },
  { label: t('Move'), tools: [
    { command: 'sketch.move', label: t('Move, turn, copy'), key: 'M', icon: S.move },
    { command: 'sketch.scale', label: t('Scale'), icon: S.scale },
  ] },
];

export const PATTERN = (): CadTool[] => [
  { command: 'sketch.mirror', label: t('Mirror'), icon: S.sketch_mirror },
  { command: 'sketch.pattern.rectangular', label: t('Copies in rows'), icon: S.pattern_rect },
  { command: 'sketch.pattern.circular', label: t('Copies around a center'), icon: S.pattern_circ },
];

export const DIMENSION = (): CadTool => ({ command: 'sketch.dimension', label: t('Dimension'), key: 'D', icon: S.dimension });

export const RELATE = (): CadTool[] => [
  { command: 'sketch.constraint.horizontal_vertical', label: t('Horizontal or vertical'), icon: S.c_hv },
  { command: 'sketch.constraint.coincident', label: t('Join points'), icon: S.c_coincident },
  { command: 'sketch.constraint.parallel', label: t('Parallel'), icon: S.c_parallel },
  { command: 'sketch.constraint.perpendicular', label: t('Perpendicular'), icon: S.c_perpendicular },
  { command: 'sketch.constraint.tangent', label: t('Tangent'), icon: S.c_tangent },
  { command: 'sketch.constraint.equal', label: t('Equal'), icon: S.c_equal },
  { command: 'sketch.constraint.midpoint', label: t('On the middle'), icon: S.c_midpoint },
  { command: 'sketch.constraint.concentric', label: t('Same center'), icon: S.c_concentric },
  { command: 'sketch.constraint.collinear', label: t('In one line'), icon: S.c_collinear },
  { command: 'sketch.constraint.symmetry', label: t('Symmetric'), icon: S.c_symmetry },
  { command: 'sketch.constraint.fix', label: t('Fix in place'), icon: S.c_fix },
];

export const REPORT = (): CadTool => ({ command: 'sketch.inspect', label: t('Sketch report'), icon: S.report });

export const VALUES = (): CadTool[] => [
  { command: 'parameters.change', label: t('Named values and formulas'), icon: S.params },
  { command: 'config.table', label: t('Table of sizes'), icon: S.configuration_table },
];

export const TEXT_ICON = S.text;
export const GUIDE_ICON = S.construction;
export const AUTO_ICON = S.auto_dimension;
export const REPAIR_ICON = S.repair;
export const INSERT_ICON = S.insert;
export const SHOW_ICON = S.shows;
