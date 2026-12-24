// Turns a decoded picture into colours and draws it in the size and at the place of the window.
// `filter.bin` holds the compiled shaders; the test `the_shaders_are_up_to_date` makes it.

cbuffer Settings : register(b0)
{
    float4 colours[3];  // Encoded red, green and blue from brightness, blue, red and one.
    float4 range;       // Light of black and white on the screen; reach of its table; exposure.
    float4 film;        // Light of black before the exposure, where bright colours start to turn
                        // white, one by the share of it shown there, and the power of HLG.
    float2 pixel;       // Size of one, of 1.
    float exponent;
    float shift;        // Where the colour lies beside the brightness, of 1.
    float4 deband;      // Threshold, range, grain and rounds.
    float sharpen;
    float noise;        // Of the last bit of the screen.
    float seed;
    uint mode;          // 0: as it is. 1: HDR for a normal screen. 2: HDR for an HDR screen.
                        // 3: BT.2020 for a normal screen.
    uint whole;         // The first texture holds all colours.
    float bright;       // Light at the end of the file's scale.
    uint2 counts;       // Pairs of readings for each point, across and down in the window. 0 if
                        // each point shows one of the picture.
    uint turned;        // Across in the window is down in the picture.
    uint fine;          // The colours are read with the plan for them.
    float4 places;      // Of the window's start in the picture and the way to the next point,
                        // across and down.
};

Texture2D first : register(t0);
Texture2D second : register(t1);
Texture2D tables : register(t2); // Light in the file, light on the screen, and two about hues.
Texture2D plan : register(t3);   // Rows of pairs of readings for each point across, then for each down
                                 // in the window: a place in the picture and how much it counts.
Texture2D gathered : register(t4); // The first texture in the width of the window.
Texture2D colour_plan : register(t5);
Texture2D gathered_colour : register(t6);
SamplerState smooth : register(s0);

float4 corners(uint id : SV_VertexID) : SV_Position
{
    float2 at = float2(id & 1, id >> 1) * 2;
    return float4(at.x * 2 - 1, 1 - at.y * 2, 0, 1);
}

float3 read(float2 at)
{
    float4 a = first.SampleLevel(smooth, at, 0);
    if (whole)
        return a.rgb;
    return float3(a.r, second.SampleLevel(smooth, float2(at.x + shift, at.y), 0).rg);
}

float2 in_picture(float across, float down)
{
    return turned ? float2(down, across) : float2(across, down);
}

// The first step to another size: across, for each row of the picture. Two steps need far fewer
// readings than one. The colours come in a step of their own, as the first texture.
float4 gather(float4 position : SV_Position) : SV_Target
{
    float2 size;
    first.GetDimensions(size.x, size.y);
    float down = position.y / (turned ? size.x : size.y);
    float4 sum = 0;
    [loop] for (uint i = 0; i < counts.x; i++)
    {
        float4 across = plan.Load(int3(position.x, i, 0));
        sum += first.SampleLevel(smooth, in_picture(across.x, down), 0) * across.y;
        sum += first.SampleLevel(smooth, in_picture(across.z, down), 0) * across.w;
    }
    return sum;
}

// The second step: down.
float4 fetch(Texture2D from, Texture2D with, float2 here)
{
    float2 size;
    from.GetDimensions(size.x, size.y);
    float4 sum = 0;
    [loop] for (uint i = 0; i < counts.y; i++)
    {
        float4 down = with.Load(int3(here.y, counts.x + i, 0));
        sum += from.SampleLevel(smooth, float2(here.x / size.x, down.x), 0) * down.y;
        sum += from.SampleLevel(smooth, float2(here.x / size.x, down.z), 0) * down.w;
    }
    return sum;
}

float3 scaled(float2 here, float2 at)
{
    if (counts.x == 0)
        return read(at);
    float4 value = fetch(gathered, plan, here);
    if (whole)
        return value.rgb;
    if (fine)
        return float3(value.r, fetch(gathered_colour, colour_plan, here).rg);
    return float3(value.r, second.SampleLevel(smooth, float2(at.x + shift, at.y), 0).rg);
}

float random(float2 at)
{
    return frac(sin(dot(at, float2(12.9898, 78.233))) * 43758.5453);
}

// Light is a share of 10000 cd/m2. IPT with a little crosstalk, as libplacebo has it.
static const float3x3 CONES = { 0.412022, 0.523918, 0.064059, 0.166657, 0.720396, 0.112947, 0.024112, 0.075476, 0.900412 };
static const float3x3 FROM_CONES = { 3.436974, -2.506918, 0.069943, -0.791080, 1.983623, -0.192543, -0.025726, -0.099143, 1.124869 };
static const float3x3 NARROW_CONES = { 0.295756, 0.623074, 0.081170, 0.156190, 0.727252, 0.116558, 0.035102, 0.156591, 0.808307 };
static const float3x3 FROM_NARROW_CONES = { 6.173805, -5.321142, 0.147337, -1.324075, 2.560308, -0.236233, -0.011599, -0.264921, 1.276520 };
static const float3x3 IPT = { 0.4, 0.4, 0.2, 4.455, -4.851, 0.396, 0.8056, 0.3572, -1.1628 };
static const float3x3 FROM_IPT = { 1, 0.097569, 0.205226, 1, -0.113876, 0.133217, 1, 0.032615, -0.676887 };
static const float3 BRIGHTNESS = { 0.2627, 0.678, 0.0593 };

float4 to_pq(float4 light)
{
    float4 y = pow(max(light, 0), 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * y) / (1 + 18.6875 * y), 78.84375);
}

float3 from_pq(float3 value)
{
    float3 p = pow(max(value, 0), 1 / 78.84375);
    return pow(max(p - 0.8359375, 0) / (18.8515625 - 18.6875 * p), 1 / 0.1593017578125);
}

float most(float3 colour)
{
    return max(colour.r, max(colour.g, colour.b));
}

// A value from 0 to 1 in a row of this length.
float look_up(uint row, float length, float value)
{
    float place = saturate(value) * (length - 1);
    float low = floor(place);
    float a = tables.Load(int3(low, row, 0)).r;
    float b = tables.Load(int3(min(low + 1, length - 1), row, 0)).r;
    return lerp(a, b, place - low);
}

float3 encoded(float3 value)
{
    float4 input = float4(value, 1);
    float3 result = saturate(float3(dot(colours[0], input), dot(colours[1], input), dot(colours[2], input)));
    return exponent != 1 ? pow(result, exponent) : result;
}

float3 light(float3 value)
{
    float3 result = float3(look_up(0, 1024, value.r), look_up(0, 1024, value.g), look_up(0, 1024, value.b));
    if (film.w != 0)
        result *= pow(max(dot(result, BRIGHTNESS), 1e-9), film.w);
    return result * bright;
}

// Fits the brightness to the screen. Each cone of the eye gets a part of its own curve, so strong
// light turns white as on film.
float3 fitted(float3 colour)
{
    float3 cones = mul(CONES, colour);
    float strongest = most(colour);
    float4 value = to_pq(float4(cones, strongest)) / range.z;
    float3 shown = float3(look_up(1, 256, value.x), look_up(1, 256, value.y), look_up(1, 256, value.z));
    float gain = max(look_up(1, 256, value.w) - film.x, 0) / max(strongest, 1e-9);
    float white = strongest > film.y ? saturate(1 - gain * film.z) : 0;
    float3 share = 0.3 * lerp(saturate(cones / max(most(cones), 1e-9)), 1, white * white);
    return range.w * (film.x + mul(FROM_CONES, lerp(cones * gain, shown - film.x, share)));
}

// BT.2020 to the colours of a normal screen: those it has stay, the others move closer together.
float3 narrowed(float3 colour)
{
    float3 ipt = mul(IPT, to_pq(float4(mul(CONES, colour), 0)).rgb);
    float3 same = mul(IPT, to_pq(float4(mul(NARROW_CONES, colour), 0)).rgb);
    float hue = atan2(ipt.z, ipt.y) / 6.2831853 + 0.5;
    float strength = length(ipt.yz) / look_up(2, 129, hue);
    ipt = lerp(ipt, same, 0.8 * smoothstep(0.3, 1, strength));
    float3 result = mul(FROM_NARROW_CONES, from_pq(mul(FROM_IPT, ipt)));
    float high = most(result);
    float low = min(result.r, min(result.g, result.b));
    float white = range.y;
    float peak = max(look_up(3, 129, hue), high) / white;
    if (peak > 1)
    {
        // 0.49 and 1.4 come from the knee at 0.7.
        float a = -0.49 * (peak - 1) / (0.49 - 1.4 + peak);
        float b = (0.49 - 1.4 * peak + peak) / max(peak - 1, 1e-6);
        float scale = (b * b + 1.4 * b + 0.49) / (b - a);
        float3 x = min(result / white, peak);
        float3 soft = x > 0.7 ? scale * (x + a) / (x + b) * white : result;
        result = lerp(result, soft, 1 - max(low, 0) / max(high, 1e-6));
    }
    return result;
}

float4 paint(float4 position : SV_Position) : SV_Target
{
    float2 middle = places.xz + places.yw * position.xy;
    float2 at = in_picture(middle.x, middle.y);
    float3 value = scaled(position.xy, at);
    float2 place = position.xy + seed;
    [loop] for (int i = 1; i <= (int)deband.w; i++)
    {
        float distance = random(place + i) * deband.y * i;
        float angle = random(place.yx - i) * 6.2831853;
        float2 to = float2(cos(angle), sin(angle)) * distance * pixel;
        float2 side = float2(-to.y * pixel.x / pixel.y, to.x * pixel.y / pixel.x);
        float3 around = (read(at + to) + read(at - to) + read(at + side) + read(at - side)) / 4;
        value = abs(value - around) <= deband.x / i ? around : value;
    }
    if (deband.w > 0)
    {
        float3 grain = float3(random(place), random(place + 7), random(place + 13)) - 0.5;
        // None in black and in grey colours.
        value += grain * min(abs(value - (whole ? 0 : float3(0, 0.5, 0.5))), deband.z);
    }
    if (sharpen != 0)
    {
        float2 a = 1.2 * pixel, b = 1.5 * pixel;
        float3 corner = read(at + a) + read(at - a) + read(at + float2(a.x, -a.y)) + read(at + float2(-a.x, a.y));
        float3 cross = read(at + float2(b.x, 0)) + read(at - float2(b.x, 0)) + read(at + float2(0, b.y)) + read(at - float2(0, b.y));
        float3 soft = value * 0.859375 - cross * 0.1171875 - corner * 0.09765625;
        value += soft * sharpen;
    }
    float3 result = encoded(value);
    if (mode == 1 || mode == 2)
        result = fitted(light(result));
    if (mode == 3)
        result = lerp(range.x, range.y, pow(result, 2.2));
    if (mode == 1 || mode == 3)
        result = pow(saturate((narrowed(result) - range.x) / (range.y - range.x)), 1 / 2.2);
    if (mode == 2)
        result = to_pq(float4(result, 0)).rgb;
    return float4(result + (random(place * 1.37) - 0.5) * noise, 1);
}

RWByteAddressBuffer sums : register(u0);
groupshared uint counted, average, together, strongest;

// Adds up how bright the picture is: over all groups of points the number of those that are not
// black, their average brightness, the average of their largest colours, and the largest of all.
[numthreads(16, 16, 1)]
void measure(uint3 id : SV_DispatchThreadID, uint index : SV_GroupIndex)
{
    if (index == 0)
        counted = average = together = strongest = 0;
    GroupMemoryBarrierWithGroupSync();
    // Four points share one colour.
    float2 at = (id.xy * 2 + 1) * pixel;
    if (all(at < 1))
    {
        float4 four = first.GatherRed(smooth, at);
        float2 colour = second.SampleLevel(smooth, at, 0).rg;
        float3 mean = light(encoded(float3(dot(four, 0.25), colour)));
        float3 high = light(encoded(float3(max(max(four.x, four.y), max(four.z, four.w)), colour)));
        float4 value = to_pq(float4(dot(mean, BRIGHTNESS), most(high), 0, 0));
        uint shine = uint(16383 * value.x * smoothstep(0, 0.01, value.x));
        if (shine > 0)
        {
            InterlockedAdd(counted, 1);
            InterlockedAdd(average, shine);
            InterlockedAdd(together, uint(262143 * saturate(most(mean))));
            InterlockedMax(strongest, uint(65535 * value.y));
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (index == 0 && counted > 0)
    {
        sums.InterlockedAdd(0, 1);
        sums.InterlockedAdd(4, average / counted);
        sums.InterlockedAdd(8, together / counted);
        sums.InterlockedMax(12, strongest);
    }
}
