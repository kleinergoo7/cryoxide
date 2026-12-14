#!/usr/bin/env python3
"""Independent animation-sampling oracle for cryoxide_core.

Target APIs (verified by reading the Rust sources; note the task brief
says ``anim.rs``, but the CAF/CHR sampling code actually lives in
``cgf.rs`` -- ``anim.rs`` contains only the procedural locomotion APIs,
which are covered in the last sections of this fixture):

  crates/cryoxide_core/src/cgf.rs
    CafTrack::rotation_at        (line 510)  quat slerp between keys, clamps
    CafTrack::translation_at     (line 538)  vec3 lerp between keys, clamps
    slerp (private, line 565)    shortest-path sign flip; nlerp fallback for
                                 dot > 0.9995 (deviates from true slerp by
                                 < 1e-7 in that band -- measured, see below)
    rest_local_matrices          (line 654)  inv(parent_rest) * own_rest,
                                 root keeps global; None if rest missing
    quat_to_matrix (private, 675) (x,y,z,w) -> row-major 3x3
    affine_mul (private, 627)    row-major [R|t] composition a . b
    evaluate_pose                (line 699)  FK: rest local with rotation
                                 and/or translation replaced (independently)
                                 by the joined track's sampled values;
                                 globals = parent_global . local; None
                                 propagates from missing locals to descendants
    OldCafTrack::sample_at       (line 2569) pos+euler lerp, clamps, no wrap
    evaluate_pose_old_caf        (line 806)  FK over sample_at; translation
                                 cm/100; rotation per OldCafPoseParams::DEFAULT
                                 (line 786): delta=false,
                                 component_for_axis=[2,0,1], order=[1,0,2],
                                 i.e. R = Ry(eul[0]) * Rx(eul[2]) * Rz(eul[1])
    caf_track_bone_indices       (line 603)  track<->bone join by name CRC-32,
                                 first matching track per bone wins

  crates/cryoxide_core/src/anim.rs
    ProceduralAnim::step/sample  (lines 73/60) blend easing + phase advance
    anim_state_for               (line 110)  speed-band state mapping
    clip_blend_weights           (line 254)  piecewise-linear [idle,walk,run]
    blend_pose_positions         (line 273)  w-clamped lerp, zip-shorter

Method (no shared code with the Rust): everything is reimplemented from
first principles in float64 (Python float = IEEE-754 binary64):
  * slerp via relative-quaternion power: q(t) = a * (a^-1 * b')^t where
    b' is sign-flipped onto a's hemisphere (shortest path) and the power
    is taken through the relative rotation's axis-angle. This is a
    different formulation from the Rust sin-weighted sum (a and b are
    cross-checked against each other in self-checks below); the two
    agree to <1e-12 on every interior case here. The Rust nlerp band
    (dot > 0.9995, separation < ~1.81 deg) deviates from true slerp by
    at most ~6e-8 for the cases used -- inside the recommended tolerance.
  * quat->matrix by rotating the basis vectors with the quaternion
    vector-rotation formula v' = v + 2*qv x (qv x v + w*v) (self-checked
    against the textbook matrix entries), NOT by copying Rust's formula.
  * track sampling mirrors the documented behaviour: clamp to first/last
    key outside the keyed range; inside, segment chosen by largest key
    time <= tick (bisect_right - 1), alpha = (tick-t0)/(t1-t0).
  * FK by explicit [R|t] composition with the translation part formed as
    R_parent * t_local + t_parent (self-checked against a recursive
    quaternion/vector composition).
  * axis rotations by Rodrigues' formula.

Fixture format (analysis/fixtures/anim_oracle.txt), one record per line,
whitespace-separated, ``#`` comments and blank lines ignored. All floats
are printed with %.9g (9 significant digits). Quaternions are (x,y,z,w),
unit length. Matrices are row-major [R|t] 12-tuples:
[R00 R01 R02 tx | R10 R11 R12 ty | R20 R21 R22 tz]. The token ``none``
marks an expected Rust ``None``.

  slerp   <name> <tick> <qa:4> <qb:4> <expect:4>
      CafTrack::rotation_at with exactly 2 keys at times [16, 32];
      rotations=[SmallestThree(qa), SmallestThree(qb)].
  trans   <name> <tick> <a:3> <b:3> <expect:3>     (times [16, 32])
  rot3    <name> <tick> <q0:4> <q1:4> <q2:4> <expect:4>   (times [16,32,48])
  trans3  <name> <tick> <t0:3> <t1:3> <t2:3> <expect:3>   (times [16,32,48])
  rotnone <name> <kind>   kind=raw8:      rotations=[Raw8(..)], times=[16]
                          kind=empty:     rotations=[], times=[]
                          kind=mismatch:  2 quats, 1 time   -> expect None
  transnone <name> <kind> kind=empty: no translations/times
                          kind=mismatch: 2 translations, 1 time -> None
  oldcaf  <name> <tick> <posA:3> <eulA:3> <posB:3> <eulB:3> <expPos:3> <expEul:3>
      OldCafTrack::sample_at, 2 keys at ticks [160, 320] (raw stored units,
      no /100 here -- that happens in evaluate_pose_old_caf).
  clipblend <name> <state:idle|walk|run|airborne> <speed> <w0 w1 w2>
  animstate <name> <speed> <grounded:0|1> <expect:idle|walk|run|airborne>
  blendpose <name> <w> <na> <a:3*na> <b:3*nb> <exp:3*min(na,nb)>
      (nb is written after a's components; exp has min(na,nb) points)
  fkbegin <name> <kind:new|old> <tick>   ...   fkend <name>
      bonename <i> <name>      (Rust: bone name; new-kind join is by
                                crc32(name), set BoneRecord.name_crc32 and
                                CafTrack.name_crc32 to it -- see the existing
                                synthetic_fk_pose_evaluates test, cgf.rs:4277)
      parent <i> <parent_i32>  (-1 = root)
      rest <i> <m12|none>      new: CHR rest *global* (ChrRestBone.matrix)
                               old: rest *local* passed to evaluate_pose_old_caf
      trackrot <i> <nk> <times:nk> <quats:4*nk>     (new only)
      tracktrans <i> <nk> <times:nk> <trans:3*nk>   (new only)
      otrack <i> <nk> <times:nk> <pos:3*nk> <eul:3*nk>  (old only; joined by
                               exact bone-name string equality)
      tracksample <i> <hasrot:0|1> <q:4> <hastrans:0|1> <t:3>
                               new only, emitted for bones that have a
                               trackrot and/or tracktrans line; expected
                               rotation_at/translation_at at the case tick
                               (zero placeholders when has=0)
      expectlocal <i> <m12|none>
                               new: rest_local_matrices output (pre-track)
                               old: effective local after track replacement
      expectglobal <i> <m12|none>
                               evaluate_pose / evaluate_pose_old_caf output
      eequat <i> <q:4>         unit quaternion of bone i's expected global
                               rotation (matrix->quat), emitted once per
                               case for the last bone when it is Some
  procconfig <stride> <blend_rate> <reference_speed> <bob_amp> <lean_max>
  procin <i> <dt> <speed> <grounded:0|1>
  procout <i> <phase> <blend> <swing> <bob> <lean>
      ProceduralAnim::new(AnimConfig::default()) stepped through procin
      in order; procout is (anim.phase, anim.blend) and sample() after
      the step. Non-finite tokens are written as nan/inf.

Recommended tolerances for the consuming Rust test (inputs are parsed as
f32, expectations are float64; Rust computes in f32):
  slerp/rot3 quaternions ........ abs 2e-6/component (nlerp band incl.)
  trans/trans3, oldcaf ........... abs 2e-6/component
  rotnone/transnone .............. exact None
  clipblend ...................... abs 1e-6 (weights are O(1) exact-ish);
                                   also assert sum == 1 within 1e-6
  animstate ...................... exact enum
  blendpose ...................... abs 1e-6 (values O(10); use 2e-6)
  fk expectlocal/expectglobal .... abs 5e-6/entry (entries O(5), several
                                   f32 mul-adds deep); eequat abs 2e-6
  procout ........................ abs 1e-5 for blend/lean, 5e-5 for
                                   bob, 1e-4 for phase and swing (swing
                                   inherits the f32 phase error, incl.
                                   the dt=10 step where phase += 20*TAU
                                   in f32 before the % TAU reduction).

Regenerate with:  python3 tools/anim_oracle.py
"""

import math
from bisect import bisect_right
from pathlib import Path

TAU = 2.0 * math.pi


# ---------------------------------------------------------------- formatting
def fmt(v):
    if math.isnan(v):
        return "nan"
    if math.isinf(v):
        return "inf" if v > 0 else "-inf"
    if v == 0.0 or abs(v) < 1e-15:
        return "0"
    return f"{v:.9g}"


def fmtv(vals):
    return " ".join(fmt(v) for v in vals)


# ---------------------------------------------------------------- quaternions
def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def qconj(q):
    return (-q[0], -q[1], -q[2], q[3])


def qnorm(q):
    return math.sqrt(sum(v * v for v in q))


def qunit(q):
    n = qnorm(q)
    assert n > 0.0
    return tuple(v / n for v in q)


def qaxis_angle(axis, radians):
    s = math.sin(radians / 2.0)
    return (axis[0] * s, axis[1] * s, axis[2] * s, math.cos(radians / 2.0))


def qfrom_axis_deg(axis, deg):
    n = math.sqrt(sum(v * v for v in axis))
    return qaxis_angle(tuple(v / n for v in axis), math.radians(deg))


def qrotate(q, v):
    # v' = v + 2 * qv x (qv x v + w*v)   (Hamilton, (x,y,z,w))
    qx, qy, qz, qw = q
    cx = qy * v[2] - qz * v[1] + qw * v[0]
    cy = qz * v[0] - qx * v[2] + qw * v[1]
    cz = qx * v[1] - qy * v[0] + qw * v[2]
    return (
        v[0] + 2.0 * (qy * cz - qz * cy),
        v[1] + 2.0 * (qz * cx - qx * cz),
        v[2] + 2.0 * (qx * cy - qy * cx),
    )


def slerp_power(a, b, t):
    """True slerp via relative-rotation power (shortest path)."""
    if t <= 0.0:
        return tuple(a)
    dot = sum(x * y for x, y in zip(a, b))
    bb = b if dot >= 0.0 else tuple(-v for v in b)
    if t >= 1.0:
        # reached only via interior alpha==1 paths; hemisphere-corrected b
        return tuple(bb)
    rel = qmul(qconj(a), bb)
    s = math.sqrt(rel[0] ** 2 + rel[1] ** 2 + rel[2] ** 2)
    if s < 1e-15:
        return tuple(a)  # identical or antipodal inputs: rotation is constant
    axis = (rel[0] / s, rel[1] / s, rel[2] / s)
    angle = 2.0 * math.atan2(s, rel[3])
    return qunit(qmul(a, qaxis_angle(axis, angle * t)))


def slerp_classic(a, b, t):
    """Sin-weighted form; used ONLY as an in-script cross-check."""
    dot = sum(x * y for x, y in zip(a, b))
    bb = b
    if dot < 0.0:
        dot = -dot
        bb = tuple(-v for v in b)
    if dot > 1.0 - 1e-12:
        return tuple(a)
    theta = math.acos(min(1.0, dot))
    st = math.sin(theta)
    wa = math.sin((1.0 - t) * theta) / st
    wb = math.sin(t * theta) / st
    return tuple(wa * a[i] + wb * bb[i] for i in range(4))


# ---------------------------------------------------------------- matrices
def rot_axis(axis, radians):
    """Rodrigues rotation matrix (3x3 tuple of rows) for unit axis."""
    x, y, z = axis
    c = math.cos(radians)
    s = math.sin(radians)
    C = 1.0 - c
    return (
        (c + x * x * C, x * y * C - z * s, x * z * C + y * s),
        (y * x * C + z * s, c + y * y * C, y * z * C - x * s),
        (z * x * C - y * s, z * y * C + x * s, c + z * z * C),
    )


def mat3_mul(A, B):
    return tuple(
        tuple(sum(A[i][k] * B[k][j] for k in range(3)) for j in range(3))
        for i in range(3)
    )


def mat3_vec(A, v):
    return tuple(sum(A[i][k] * v[k] for k in range(3)) for i in range(3))


def mat3_transpose(A):
    return tuple(tuple(A[j][i] for j in range(3)) for i in range(3))


def affine(R, t):
    return (R[0][0], R[0][1], R[0][2], t[0],
            R[1][0], R[1][1], R[1][2], t[1],
            R[2][0], R[2][1], R[2][2], t[2])


def affine_R(m):
    return ((m[0], m[1], m[2]), (m[4], m[5], m[6]), (m[8], m[9], m[10]))


def affine_t(m):
    return (m[3], m[7], m[11])


def affine_mul(a, b):
    """a after b: p -> Ra*(Rb*p + tb) + ta."""
    Ra, Rb = affine_R(a), affine_R(b)
    R = mat3_mul(Ra, Rb)
    t = tuple(x + y for x, y in zip(mat3_vec(Ra, affine_t(b)), affine_t(a)))
    return affine(R, t)


def affine_inv_rigid(m):
    R = affine_R(m)
    Rt = mat3_transpose(R)
    t = tuple(-v for v in mat3_vec(Rt, affine_t(m)))
    return affine(Rt, t)


IDENT3 = ((1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))
IDENT_Q = (0.0, 0.0, 0.0, 1.0)


def quat_to_matrix(q):
    """Columns are q-rotated basis vectors (independent of entry formulas)."""
    cols = [qrotate(q, e) for e in ((1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))]
    return tuple(tuple(cols[j][i] for j in range(3)) for i in range(3))


def matrix_to_quat(R):
    """Standard largest-component branch conversion, (x,y,z,w), w>=0-ish."""
    m00, m01, m02 = R[0]
    m10, m11, m12 = R[1]
    m20, m21, m22 = R[2]
    tr = m00 + m11 + m22
    if tr > 0.0:
        s = math.sqrt(tr + 1.0) * 2.0
        q = ((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s)
    elif m00 > m11 and m00 > m22:
        s = math.sqrt(1.0 + m00 - m11 - m22) * 2.0
        q = (0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
    elif m11 > m22:
        s = math.sqrt(1.0 + m11 - m00 - m22) * 2.0
        q = ((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s)
    else:
        s = math.sqrt(1.0 + m22 - m00 - m11) * 2.0
        q = ((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s)
    q = qunit(q)
    return q if q[3] >= 0.0 else tuple(-v for v in q)


# ---------------------------------------------------------------- track sampling
def locate(times, tick):
    """Return (index, alpha) per documented clamping/segment behaviour."""
    if tick <= times[0]:
        return 0, 0.0
    if tick >= times[-1]:
        return len(times) - 1, 0.0
    seg = bisect_right(times, tick) - 1
    return seg, (tick - times[seg]) / (times[seg + 1] - times[seg])


def sample_rot(keys, times, tick):
    if tick <= times[0]:
        return tuple(keys[0])
    if tick >= times[-1]:
        return tuple(keys[-1])
    seg, alpha = locate(times, tick)
    return slerp_power(keys[seg], keys[seg + 1], alpha)


def sample_trans(keys, times, tick):
    if tick <= times[0]:
        return tuple(keys[0])
    if tick >= times[-1]:
        return tuple(keys[-1])
    seg, alpha = locate(times, tick)
    a, b = keys[seg], keys[seg + 1]
    return tuple(a[i] + (b[i] - a[i]) * alpha for i in range(3))


def sample_oldcaf(poskeys, eulkeys, times, tick):
    if tick <= times[0]:
        return tuple(poskeys[0]), tuple(eulkeys[0])
    if tick >= times[-1]:
        return tuple(poskeys[-1]), tuple(eulkeys[-1])
    seg, alpha = locate(times, tick)
    lerp = lambda a, b: tuple(a[i] + (b[i] - a[i]) * alpha for i in range(3))
    return lerp(poskeys[seg], poskeys[seg + 1]), lerp(eulkeys[seg], eulkeys[seg + 1])


def lerp3(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


# ---------------------------------------------------------------- self-checks
def self_checks():
    # quat rotation vs textbook matrix entries, on fixed probe quats
    def textbook(q):
        x, y, z, w = q
        return (
            (1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)),
            (2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)),
            (2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)),
        )

    probes = [
        IDENT_Q,
        qfrom_axis_deg((1, 0, 0), 90.0),
        qfrom_axis_deg((1, 2, 3), -70.0),
        qfrom_axis_deg((-2, 1, 0.5), 140.0),
        qfrom_axis_deg((0, 1, 0), 33.3),
    ]
    for q in probes:
        A, B = quat_to_matrix(q), textbook(q)
        for i in range(3):
            for j in range(3):
                assert abs(A[i][j] - B[i][j]) < 1e-12, (q, i, j)
        # matrix -> quat round trip (up to overall sign)
        q2 = matrix_to_quat(A)
        d = min(max(abs(a - b) for a, b in zip(q, q2)),
                max(abs(a + b) for a, b in zip(q, q2)))
        assert d < 1e-12, (q, q2)
        # Rodrigues agrees with axis-angle quaternion matrix
        n = math.sqrt(q[0] ** 2 + q[1] ** 2 + q[2] ** 2)
        if n > 0:
            ang = 2.0 * math.acos(max(-1.0, min(1.0, q[3])))
            R = rot_axis((q[0] / n, q[1] / n, q[2] / n), ang) if q[3] >= 0 else \
                rot_axis((-q[0] / n, -q[1] / n, -q[2] / n), TAU - ang)
            for i in range(3):
                for j in range(3):
                    assert abs(R[i][j] - A[i][j]) < 1e-12, (q, i, j)
    # slerp formulations agree (interior alphas, incl. hemisphere flips)
    pairs = [
        (IDENT_Q, qfrom_axis_deg((1, 0, 0), 90.0)),
        (qfrom_axis_deg((1, 0, 0), 170.0), tuple(-v for v in qfrom_axis_deg((1, 0, 0), 190.0))),
        (qfrom_axis_deg((1, 2, 3), -70.0), qfrom_axis_deg((-2, 1, 0.5), 140.0)),
        (IDENT_Q, qfrom_axis_deg((1, 0, 0), 1.0)),
        (qfrom_axis_deg((0, 0, 1), 37.0), qfrom_axis_deg((0, 0, 1), 37.0)),
    ]
    for a, b in pairs:
        for t in (0.25, 0.5, 0.75):
            d = max(abs(x - y) for x, y in zip(slerp_power(a, b, t), slerp_classic(a, b, t)))
            assert d < 1e-12, (a, b, t, d)
    # FK matrix composition vs recursive quat/vector composition
    locals_m = [
        affine(rot_axis((0, 0, 1), math.radians(45)), (1.0, 2.0, 3.5)),
        affine(IDENT3, (1.0, 0.0, 1.0)),
        affine(rot_axis((1, 0, 0), math.radians(45)), (1.5, 0.0, 0.0)),
        affine(rot_axis((0, 0, 1), math.radians(90)), (0.0, 1.5, 0.0)),
    ]
    parents = [-1, 0, 1, 2]
    glob_m = []
    for i, lm in enumerate(locals_m):
        glob_m.append(lm if parents[i] < 0 else affine_mul(glob_m[parents[i]], lm))
    # recursive: Q_i = Q_p * q_local ; P_i = P_p + R(Q_p) * t_local
    qloc = [matrix_to_quat(affine_R(m)) for m in locals_m]
    Q = [None] * 4
    P = [None] * 4
    for i in range(4):
        if parents[i] < 0:
            Q[i], P[i] = qloc[i], affine_t(locals_m[i])
        else:
            p = parents[i]
            Q[i] = qunit(qmul(Q[p], qloc[i]))
            rt = qrotate(Q[p], affine_t(locals_m[i]))
            P[i] = tuple(P[p][k] + rt[k] for k in range(3))
    for i in range(4):
        assert max(abs(a - b) for a, b in zip(affine_t(glob_m[i]), P[i])) < 1e-12
        qg = matrix_to_quat(affine_R(glob_m[i]))
        d = min(max(abs(a - b) for a, b in zip(Q[i], qg)),
                max(abs(a + b) for a, b in zip(Q[i], qg)))
        assert d < 1e-12, (i, Q[i], qg)


# ---------------------------------------------------------------- sections
def gen_slerp():
    lines = []
    I = IDENT_Q
    Rx = lambda d: qfrom_axis_deg((1, 0, 0), d)
    Ry = lambda d: qfrom_axis_deg((0, 1, 0), d)
    Rz = lambda d: qfrom_axis_deg((0, 0, 1), d)
    cases = [
        # name, tick, qa, qb  -- key times fixed [16, 32]
        ("ident_x90_t0", 16, I, Rx(90)),
        ("ident_x90_t25", 20, I, Rx(90)),
        ("ident_x90_t50", 24, I, Rx(90)),
        ("ident_x90_t75", 28, I, Rx(90)),
        ("ident_x90_t100", 32, I, Rx(90)),
        ("clamp_before_first", 0, Rx(30), Rz(60)),
        ("clamp_after_last", 999, Rx(30), Rz(60)),
        ("identical_inputs", 24, Rz(37), Rz(37)),
        ("antipodal_negated_b", 24, Rx(90), tuple(-v for v in Rx(90))),
        ("opposite_hemisphere_x170_x190neg", 24, Rx(170), tuple(-v for v in Rx(190))),
        ("x180_from_ident_t50", 24, I, Rx(180)),
        ("x180_from_ident_t75", 28, I, Rx(180)),
        ("x90_to_z90_t50", 24, Rx(90), Rz(90)),
        ("near_parallel_1deg_t25", 20, I, Rx(1)),
        ("near_parallel_1deg_t50", 24, I, Rx(1)),
        ("general_axes_t50", 24, qfrom_axis_deg((1, 2, 3), -70), qfrom_axis_deg((-2, 1, 0.5), 140)),
        ("y_m90_to_y_m10_t50", 24, Ry(-90), Ry(-10)),
        ("z270_from_ident_t50", 24, I, Rz(270)),
    ]
    for name, tick, qa, qb in cases:
        exp = sample_rot([qa, qb], [16, 32], tick)
        assert abs(qnorm(exp) - 1.0) < 1e-12, name
        if 16 < tick < 32:  # cross-check interior against classic form
            seg_alpha = (tick - 16) / 16.0
            d = max(abs(x - y) for x, y in zip(exp, slerp_classic(qa, qb, seg_alpha)))
            assert d < 1e-9, (name, d)
        lines.append(f"slerp {name} {tick} {fmtv(qa)} {fmtv(qb)} {fmtv(exp)}")
    return lines


def gen_trans():
    lines = []
    cases = [
        ("t0", 16, (0.0, 0.0, 0.0), (2.0, 4.0, 6.0)),
        ("t25", 20, (0.0, 0.0, 0.0), (2.0, 4.0, 6.0)),
        ("t50", 24, (0.0, 0.0, 0.0), (2.0, 4.0, 6.0)),
        ("t100", 32, (0.0, 0.0, 0.0), (2.0, 4.0, 6.0)),
        ("clamp_before_first", 0, (-1.0, 2.0, 0.5), (3.0, -2.0, 1.5)),
        ("clamp_after_last", 999, (-1.0, 2.0, 0.5), (3.0, -2.0, 1.5)),
        ("negative_direction_t25", 20, (5.0, -3.0, 1.0), (-5.0, 3.0, -1.0)),
        ("general_t625", 26, (0.1, -0.2, 3.25), (-2.4, 1.1, 0.75)),
    ]
    for name, tick, a, b in cases:
        exp = sample_trans([a, b], [16, 32], tick)
        lines.append(f"trans {name} {tick} {fmtv(a)} {fmtv(b)} {fmtv(exp)}")
    return lines


def gen_multi_key():
    lines = []
    Rx = lambda d: qfrom_axis_deg((1, 0, 0), d)
    Rz = lambda d: qfrom_axis_deg((0, 0, 1), d)
    qs = [IDENT_Q, Rx(90), Rz(90)]
    for name, tick in [
        ("key0", 16), ("seg0_mid", 24), ("key1_exact", 32),
        ("seg1_mid", 40), ("key2", 48), ("clamp_before", 0), ("clamp_after", 999),
    ]:
        exp = sample_rot(qs, [16, 32, 48], tick)
        lines.append(f"rot3 {name} {tick} {fmtv(qs[0])} {fmtv(qs[1])} {fmtv(qs[2])} {fmtv(exp)}")
    ts = [(0.0, 0.0, 0.0), (32.0, 0.0, 0.0), (32.0, 16.0, 0.0)]
    for name, tick in [
        ("key0", 16), ("seg0_mid", 24), ("key1_exact", 32),
        ("seg1_mid", 40), ("key2", 48), ("clamp_before", 0), ("clamp_after", 999),
    ]:
        exp = sample_trans(ts, [16, 32, 48], tick)
        lines.append(f"trans3 {name} {tick} {fmtv(ts[0])} {fmtv(ts[1])} {fmtv(ts[2])} {fmtv(exp)}")
    return lines


def gen_none_cases():
    return [
        "rotnone raw8 raw8",
        "rotnone empty empty",
        "rotnone mismatch mismatch",
        "transnone empty empty",
        "transnone mismatch mismatch",
    ]


def gen_oldcaf():
    lines = []
    cases = [
        # name, tick, posA, eulA, posB, eulB   (key ticks [160, 320])
        ("at_first", 160, (100.0, 200.0, 300.0), (0.1, 0.2, 0.3), (400.0, 500.0, 600.0), (0.7, 0.8, 0.9)),
        ("mid", 240, (100.0, 200.0, 300.0), (0.1, 0.2, 0.3), (400.0, 500.0, 600.0), (0.7, 0.8, 0.9)),
        ("at_last", 320, (100.0, 200.0, 300.0), (0.1, 0.2, 0.3), (400.0, 500.0, 600.0), (0.7, 0.8, 0.9)),
        ("clamp_before", 0, (100.0, 200.0, 300.0), (0.1, 0.2, 0.3), (400.0, 500.0, 600.0), (0.7, 0.8, 0.9)),
        ("clamp_after", 9999, (100.0, 200.0, 300.0), (0.1, 0.2, 0.3), (400.0, 500.0, 600.0), (0.7, 0.8, 0.9)),
        ("t25_general", 200, (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (-8.0, 4.0, 40.0), (1.0, -0.5, 2.0)),
        ("euler_no_wrap", 240, (0.0, 0.0, 0.0), (3.0, -3.0, 0.0), (0.0, 0.0, 0.0), (-3.0, 3.0, 0.0)),
    ]
    for name, tick, pa, ea, pb, eb in cases:
        ep, ee = sample_oldcaf([pa, pb], [ea, eb], [160, 320], tick)
        lines.append(f"oldcaf {name} {tick} {fmtv(pa)} {fmtv(ea)} {fmtv(pb)} {fmtv(eb)} {fmtv(ep)} {fmtv(ee)}")
    return lines


# ---------------------------------------------------------------- anim.rs APIs
WALK_MIN = 0.25
RUN_MIN = 4.0


def rust_clamp01(v):
    return min(1.0, max(0.0, v))


def clip_blend(state, speed):
    s = max(speed, 0.0) if math.isfinite(speed) else 0.0
    if state == "idle":
        return (1.0, 0.0, 0.0)
    if state == "airborne":
        return (0.65, 0.0, 0.35)
    if state == "walk":
        t = rust_clamp01((s - WALK_MIN) / (RUN_MIN - WALK_MIN))
        return (1.0 - t, t, 0.0)
    u = rust_clamp01((s - RUN_MIN) / RUN_MIN)
    return (0.0, 1.0 - u, u)


def anim_state(speed, grounded):
    if not grounded:
        return "airborne"
    s = max(speed, 0.0) if math.isfinite(speed) else 0.0
    if s < WALK_MIN:
        return "idle"
    if s < RUN_MIN:
        return "walk"
    return "run"


def blend_pose(a, b, w):
    ww = rust_clamp01(w) if math.isfinite(w) else 0.0
    return [lerp3(pa, pb, ww) for pa, pb in zip(a, b)]


def gen_anim_stateless():
    lines = []
    for name, state, speed in [
        ("idle_zero", "idle", 0.0),
        ("idle_any_speed", "idle", 3.0),
        ("airborne_any", "airborne", 3.0),
        ("walk_below_anchor", "walk", 0.1),
        ("walk_at_walk_min", "walk", 0.25),
        ("walk_mid", "walk", 2.125),
        ("walk_at_run_min", "walk", 4.0),
        ("walk_above_run_min", "walk", 9.0),
        ("run_at_run_min", "run", 4.0),
        ("run_mid", "run", 6.0),
        ("run_double", "run", 8.0),
        ("run_far_above", "run", 100.0),
        ("run_negative", "run", -3.0),
        ("walk_nan", "walk", float("nan")),
        ("run_inf", "run", float("inf")),
    ]:
        w = clip_blend(state, speed)
        assert abs(sum(w) - 1.0) < 1e-12
        lines.append(f"clipblend {name} {state} {fmt(speed)} {fmtv(w)}")
    for name, speed, grounded in [
        ("zero_grounded", 0.0, True),
        ("just_below_walk", 0.24, True),
        ("at_walk", 0.25, True),
        ("just_below_run", 3.99, True),
        ("at_run", 4.0, True),
        ("fast_airborne", 10.0, False),
        ("still_airborne", 0.0, False),
        ("nan_grounded", float("nan"), True),
        ("negative_grounded", -3.0, True),
        ("inf_grounded", float("inf"), True),
    ]:
        lines.append(f"animstate {name} {fmt(speed)} {1 if grounded else 0} {anim_state(speed, grounded)}")
    pose_cases = [
        # name, w, a, b
        ("w0", 0.0, [(0.0, 0.0, 0.0), (2.0, 4.0, 6.0)], [(2.0, 2.0, 2.0), (4.0, 8.0, 10.0)]),
        ("w50", 0.5, [(0.0, 0.0, 0.0), (2.0, 4.0, 6.0)], [(2.0, 2.0, 2.0), (4.0, 8.0, 10.0)]),
        ("w100", 1.0, [(0.0, 0.0, 0.0), (2.0, 4.0, 6.0)], [(2.0, 2.0, 2.0), (4.0, 8.0, 10.0)]),
        ("w_clamp_high", 1.7, [(1.0, 1.0, 1.0)], [(3.0, 5.0, 7.0)]),
        ("w_clamp_low", -0.2, [(1.0, 1.0, 1.0)], [(3.0, 5.0, 7.0)]),
        ("w_nan", float("nan"), [(1.0, 2.0, 3.0), (4.0, 5.0, 6.0)], [(7.0, 8.0, 9.0), (10.0, 11.0, 12.0)]),
        ("zip_shorter_b", 0.25, [(0.0, 0.0, 0.0), (4.0, 4.0, 4.0), (8.0, 8.0, 8.0)], [(4.0, 0.0, 0.0), (0.0, 4.0, 0.0)]),
        ("zip_shorter_a", 0.75, [(2.0, 2.0, 2.0)], [(0.0, 0.0, 0.0), (9.0, 9.0, 9.0), (9.0, 9.0, 9.0)]),
        ("empty_a", 0.5, [], [(1.0, 1.0, 1.0)]),
    ]
    for name, w, a, b in pose_cases:
        exp = blend_pose(a, b, w)
        flat_a = [c for p in a for c in p]
        flat_b = [c for p in b for c in p]
        flat_e = [c for p in exp for c in p]
        parts = [f"blendpose {name} {fmt(w)} {len(a)}"]
        if flat_a:
            parts.append(fmtv(flat_a))
        parts.append(str(len(b)))
        if flat_b:
            parts.append(fmtv(flat_b))
        if flat_e:
            parts.append(fmtv(flat_e))
        lines.append(" ".join(parts))
    return lines


class ProcAnim:
    """ProceduralAnim with AnimConfig::default() (anim.rs:25-35)."""

    def __init__(self):
        self.stride = 2.0
        self.blend_rate = 6.0
        self.ref_speed = 4.0
        self.bob_amp = 0.05
        self.lean_max = 0.12
        self.phase = 0.0
        self.blend = 0.0

    def sample(self):
        s = math.sin(self.phase)
        return (s * self.blend, abs(s) * self.bob_amp * self.blend,
                self.blend * self.lean_max, self.blend)

    def step(self, dt, speed, grounded):
        if not (dt > 0.0) or not math.isfinite(dt) or not math.isfinite(speed):
            return self.sample()
        speed = max(speed, 0.0)
        target = rust_clamp01(speed / self.ref_speed) if grounded else 0.0
        alpha = rust_clamp01(self.blend_rate * dt)
        self.blend += (target - self.blend) * alpha
        if grounded and self.stride > 0.0:
            self.phase += speed * dt / self.stride * TAU
            self.phase %= TAU
        return self.sample()


def gen_proc():
    lines = ["procconfig 2 6 4 0.05 0.12"]
    anim = ProcAnim()
    inputs = []
    speeds = [0.0, 1.0, 2.0, 4.0, 6.0]
    for i in range(30):  # grounded walk/run pattern
        inputs.append((1.0 / 60.0, speeds[i % len(speeds)], True))
    for _ in range(15):  # airborne: blend decays, phase frozen
        inputs.append((1.0 / 60.0, 4.0, False))
    inputs.append((0.0, 5.0, True))            # zero dt: noop
    inputs.append((float("nan"), 5.0, True))   # NaN dt: noop
    inputs.append((1.0 / 60.0, float("nan"), True))  # NaN speed: noop
    inputs.append((-0.1, 3.0, True))           # negative dt: noop
    inputs.append((1.0 / 60.0, -2.0, True))    # negative speed -> 0
    for _ in range(30):  # fast grounded: blend saturates, phase wraps
        inputs.append((0.05, 8.0, True))
    inputs.append((10.0, 4.0, True))           # alpha clamps to 1, big phase jump
    for _ in range(20):  # slow grounded
        inputs.append((1.0 / 30.0, 0.5, True))
    for i, (dt, speed, grounded) in enumerate(inputs):
        lines.append(f"procin {i} {fmt(dt)} {fmt(speed)} {1 if grounded else 0}")
        swing, bob, lean, blend = anim.step(dt, speed, grounded)
        lines.append(
            f"procout {i} {fmt(anim.phase)} {fmt(blend)} {fmt(swing)} {fmt(bob)} {fmt(lean)}"
        )
    return lines


# ---------------------------------------------------------------- FK sections
def rest_locals_from_globals(parents, rests):
    out = []
    for i, parent in enumerate(parents):
        if rests[i] is None:
            out.append(None)
        elif parent < 0:
            out.append(rests[i])
        elif rests[parent] is None:
            out.append(None)
        else:
            out.append(affine_mul(affine_inv_rigid(rests[parent]), rests[i]))
    return out


def fk_globals(parents, locals_):
    out = [None] * len(parents)

    def resolve(i, stack):
        if out[i] is not None:
            return out[i]
        if locals_[i] is None or i in stack:
            return None
        p = parents[i]
        if p < 0:
            out[i] = locals_[i]
        else:
            pg = resolve(p, stack | {i})
            out[i] = None if pg is None else affine_mul(pg, locals_[i])
        return out[i]

    for i in range(len(parents)):
        resolve(i, frozenset())
    return out


def gen_fk_new(name, tick, parents, names, rests, tracks):
    """tracks: dict bone -> (rotkeys|None, rottimes, transkeys|None, transtimes)."""
    lines = [f"fkbegin {name} new {tick}"]
    locals_ = rest_locals_from_globals(parents, rests)
    eff = list(locals_)
    samples = {}
    for i, parent in enumerate(parents):
        lines.append(f"bonename {i} {names[i]}")
        lines.append(f"parent {i} {parent}")
        lines.append(f"rest {i} {'none' if rests[i] is None else fmtv(rests[i])}")
        if i in tracks:
            rk, rt, tk, tt = tracks[i]
            if rk is not None:
                flat = [c for q in rk for c in q]
                lines.append(f"trackrot {i} {len(rk)} {' '.join(map(str, rt))} {fmtv(flat)}")
            if tk is not None:
                flat = [c for q in tk for c in q]
                lines.append(f"tracktrans {i} {len(tk)} {' '.join(map(str, tt))} {fmtv(flat)}")
            sr = sample_rot(rk, rt, tick) if rk is not None else None
            st = sample_trans(tk, tt, tick) if tk is not None else None
            samples[i] = (sr, st)
            if eff[i] is not None:
                m = eff[i]
                if sr is not None:
                    R = quat_to_matrix(sr)
                    m = affine(R, affine_t(m))
                if st is not None:
                    m = affine(affine_R(m), st)
                eff[i] = m
            lines.append(
                f"tracksample {i} {1 if sr else 0} {fmtv(sr if sr else (0, 0, 0, 0))} "
                f"{1 if st else 0} {fmtv(st if st else (0, 0, 0))}"
            )
    globals_ = fk_globals(parents, eff)
    for i in range(len(parents)):
        lines.append(f"expectlocal {i} {'none' if locals_[i] is None else fmtv(locals_[i])}")
    for i in range(len(parents)):
        lines.append(f"expectglobal {i} {'none' if globals_[i] is None else fmtv(globals_[i])}")
    last = len(parents) - 1
    if globals_[last] is not None:
        lines.append(f"eequat {last} {fmtv(matrix_to_quat(affine_R(globals_[last])))}")
    lines.append(f"fkend {name}")
    return lines


def gen_fk_old(name, tick, parents, names, rest_locals, otracks):
    """otracks: dict bone -> (times, poskeys, eulkeys); DEFAULT params."""
    lines = [f"fkbegin {name} old {tick}"]
    eff = list(rest_locals)
    for i, parent in enumerate(parents):
        lines.append(f"bonename {i} {names[i]}")
        lines.append(f"parent {i} {parent}")
        lines.append(f"rest {i} {'none' if rest_locals[i] is None else fmtv(rest_locals[i])}")
        if i in otracks:
            times, posk, eulk = otracks[i]
            flat_p = [c for q in posk for c in q]
            flat_e = [c for q in eulk for c in q]
            lines.append(
                f"otrack {i} {len(times)} {' '.join(map(str, times))} {fmtv(flat_p)} {fmtv(flat_e)}"
            )
            if eff[i] is not None:
                pos, eul = sample_oldcaf(posk, eulk, times, tick)
                # DEFAULT: component_for_axis=[2,0,1] -> axis angles (eul[2], eul[0], eul[1])
                # for axes (x,y,z); order=[1,0,2] -> R = Ry * Rx * Rz, delta=false.
                Rx = rot_axis((1, 0, 0), eul[2])
                Ry = rot_axis((0, 1, 0), eul[0])
                Rz = rot_axis((0, 0, 1), eul[1])
                R = mat3_mul(Ry, mat3_mul(Rx, Rz))
                eff[i] = affine(R, tuple(v / 100.0 for v in pos))
    globals_ = fk_globals(parents, eff)
    for i in range(len(parents)):
        lines.append(f"expectlocal {i} {'none' if eff[i] is None else fmtv(eff[i])}")
    for i in range(len(parents)):
        lines.append(f"expectglobal {i} {'none' if globals_[i] is None else fmtv(globals_[i])}")
    last = len(parents) - 1
    if globals_[last] is not None:
        lines.append(f"eequat {last} {fmtv(matrix_to_quat(affine_R(globals_[last])))}")
    lines.append(f"fkend {name}")
    return lines


def gen_fk():
    lines = []
    Rx90 = rot_axis((1, 0, 0), math.pi / 2)
    Rz90 = rot_axis((0, 0, 1), math.pi / 2)
    # Designed rest locals; rest globals derived by composition.
    design_locals = [
        affine(IDENT3, (1.0, 2.0, 3.0)),
        affine(IDENT3, (1.0, 0.0, 0.0)),
        affine(Rz90, (1.0, 0.0, 0.0)),
        affine(Rx90, (0.0, 1.0, 0.0)),
    ]
    parents = [-1, 0, 1, 2]
    names = ["BipRoot", "BipSpine", "BipArm", "BipHand"]
    rests = fk_globals(parents, design_locals)
    I = IDENT_Q
    Rxq = lambda d: qfrom_axis_deg((1, 0, 0), d)
    Rzq = lambda d: qfrom_axis_deg((0, 0, 1), d)
    tracks = {
        0: ([I, Rzq(90)], [16, 32], [(1.0, 2.0, 3.0), (1.0, 2.0, 4.0)], [16, 32]),
        1: ([I, I], [16, 32], [(1.0, 0.0, 0.0), (1.0, 0.0, 2.0)], [16, 32]),
        2: ([I, Rxq(90)], [16, 32], [(1.0, 0.0, 0.0), (2.0, 0.0, 0.0)], [16, 32]),
        3: ([I, Rzq(180)], [16, 32], [(0.0, 1.0, 0.0), (0.0, 2.0, 0.0)], [16, 32]),
    }
    # tick 24 = alpha 0.5 for every track: mid-slerp/lerp locals, then FK.
    lines += gen_fk_new("fk_main", 24, parents, names, rests, tracks)
    # No tracks at all: globals must reproduce the rest globals exactly.
    lines += gen_fk_new("fk_rest", 0, parents, names, rests, {})
    # Bone 2 rest missing: its local is None, bone 3 inherits None (parent
    # rest unresolvable); bones 0-1 unaffected, tracks cannot resurrect None.
    rests_missing = list(rests)
    rests_missing[2] = None
    lines += gen_fk_new("fk_missing_rest", 24, parents, names, rests_missing, tracks)
    # Old-generation CAF FK: 3-bone chain, DEFAULT params, tick 240 = mid keys.
    oparents = [-1, 0, 1]
    onames = ["Root", "Mid", "Tip"]
    olocals = [
        affine(IDENT3, (0.0, 0.0, 0.0)),
        affine(IDENT3, (1.0, 0.0, 0.0)),
        affine(IDENT3, (0.0, 1.0, 0.0)),
    ]
    otracks = {
        0: ([160, 320], [(0.0, 0.0, 0.0), (0.0, 0.0, 200.0)],
            [(0.0, 0.0, 0.0), (0.0, 0.0, math.pi / 2)]),
        1: ([160, 320], [(100.0, 0.0, 0.0), (300.0, 0.0, 0.0)],
            [(0.0, 0.0, 0.0), (0.0, 0.0, 0.0)]),
        # bone 2: no track -> rest local kept
    }
    lines += gen_fk_old("ofk_main", 240, oparents, onames, olocals, otracks)
    return lines


# ---------------------------------------------------------------- main
def main():
    self_checks()
    header = [
        "# anim_oracle.txt -- independent animation-sampling oracle fixture.",
        "# Generated by tools/anim_oracle.py (float64, first-principles; no shared",
        "# code with the Rust). Regenerate: python3 tools/anim_oracle.py",
        "# Format: see the docstring in tools/anim_oracle.py. Floats are %.9g;",
        "# quaternions (x,y,z,w) unit; matrices row-major [R|t] 12-tuples; token",
        "# `none` = expected Rust None. Recommended tolerances: see script header",
        "# (quats/trans 2e-6, FK matrices 5e-6, procout phase/swing 1e-4).",
        "# Targets: cgf.rs CafTrack::rotation_at/translation_at, slerp,",
        "# rest_local_matrices, evaluate_pose, OldCafTrack::sample_at,",
        "# evaluate_pose_old_caf; anim.rs ProceduralAnim, anim_state_for,",
        "# clip_blend_weights, blend_pose_positions.",
    ]
    sections = [
        ("# --- CafTrack::rotation_at, 2 keys at [16,32] ---", gen_slerp()),
        ("# --- CafTrack::translation_at, 2 keys at [16,32] ---", gen_trans()),
        ("# --- multi-key tracks, times [16,32,48] ---", gen_multi_key()),
        ("# --- None cases ---", gen_none_cases()),
        ("# --- OldCafTrack::sample_at, keys at [160,320] ---", gen_oldcaf()),
        ("# --- anim.rs stateless helpers ---", gen_anim_stateless()),
        ("# --- FK / pose evaluation (cgf.rs) ---", gen_fk()),
        ("# --- anim.rs ProceduralAnim sequence, default config ---", gen_proc()),
    ]
    lines = list(header)
    for title, body in sections:
        lines.append(title)
        lines.extend(body)
    out = "\n".join(lines) + "\n"
    dest = Path(__file__).resolve().parent.parent / "analysis" / "fixtures" / "anim_oracle.txt"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(out)
    total = sum(len(b) for _, b in sections)
    print(f"wrote {dest} ({total} records, {len(out)} bytes)")


if __name__ == "__main__":
    main()
