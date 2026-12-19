// A group normally scores four rows, packing their four filter IDs in one u32.
// For short panoramas all 256 threads share the work on a single row.
struct Dimensions { width: u32, height: u32, rows: u32, pad: u32 };
@group(0) @binding(0) var<storage, read> pixels: array<u32>;
@group(0) @binding(1) var<storage, read_write> selected: array<u32>;
@group(0) @binding(2) var<uniform> extent: Dimensions;

var<workgroup> partial: array<vec4<u32>, 256>;
var<workgroup> paeth_sum: array<u32, 256>;

fn channels(p: u32) -> vec4<i32> {
    return vec4<i32>((vec4<u32>(p) >> vec4<u32>(0u, 8u, 16u, 24u)) & vec4<u32>(255u));
}

fn paeth(left: vec4<i32>, above: vec4<i32>, corner: vec4<i32>) -> vec4<i32> {
    let a = abs(above - corner);
    let b = abs(left - corner);
    let c = abs(left + above - 2 * corner);
    return select(select(corner, above, b <= c), left, (a <= b) & (a <= c));
}

fn residual_score(px: vec4<i32>, predict: vec4<i32>) -> u32 {
    let diff = (px - predict) & vec4<i32>(255);
    let cost = min(diff, vec4<i32>(256) - diff);
    return u32(cost.x + cost.y + cost.z + cost.w);
}

@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let shift = select(6u, 8u, extent.rows == 1u);
    let lanes = 1u << shift;
    let y = group.x * extent.rows + (lane >> shift);
    let local = lane & (lanes - 1u);
    // In a partial last group all threads still reach every barrier.
    let limit = select(0u, extent.width, y < extent.height);
    var sums = vec4<u32>(0);
    var extra = 0u;
    for (var x = local; x < limit; x += lanes) {
        let i = y * extent.width + x;
        let p = channels(pixels[i]);
        var a = vec4<i32>(0);
        var b = vec4<i32>(0);
        var c = vec4<i32>(0);
        if x > 0u { a = channels(pixels[i - 1u]); }
        if y > 0u {
            b = channels(pixels[i - extent.width]);
            if x > 0u { c = channels(pixels[i - extent.width - 1u]); }
        }
        sums.x += residual_score(p, vec4<i32>(0));
        sums.y += residual_score(p, a);
        sums.z += residual_score(p, b);
        sums.w += residual_score(p, (a + b) / vec4<i32>(2));
        extra += residual_score(p, paeth(a, b, c));
    }

    // Both lane counts are powers of four. Each stage reduces four disjoint
    // contributions to one. The maximum row score is 32768 * 4 * 128.
    partial[lane] = sums;
    paeth_sum[lane] = extra;
    workgroupBarrier();
    for (var step = lanes / 4u; step > 0u; step /= 4u) {
        if local < step {
            partial[lane] += partial[lane + step] + partial[lane + 2u * step] + partial[lane + 3u * step];
            paeth_sum[lane] += paeth_sum[lane + step] + paeth_sum[lane + 2u * step] + paeth_sum[lane + 3u * step];
        }
        workgroupBarrier();
    }
    if lane == 0u {
        var packed = 0u;
        for (var row = 0u; row < extent.rows; row++) {
            let at = row * lanes;
            let scores = partial[at];
            var best = 0u;
            // Keep the first minimum, including ties with Paeth.
            for (var k = 1u; k < 4u; k++) {
                if scores[k] < scores[best] { best = k; }
            }
            let chosen = select(best, 4u, paeth_sum[at] < scores[best]);
            packed |= chosen << (8u * row);
        }
        selected[group.x] = packed;
    }
}
