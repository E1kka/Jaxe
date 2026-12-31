// The scene G-buffer stores an octahedral world normal in two 12-bit
// coordinates across GBA, with perceptual roughness in R.
Texture2D<float4> diffuse : register(t0);
Texture2D<float4> material : register(t1);
Texture2D<float4> specular : register(t2);
Texture2D<float4> hit : register(t3);

RWTexture2D<float4> diffuseOut : register(u0);
RWTexture2D<float4> specularOut : register(u1);
RWTexture2D<float4> normalOut : register(u2);
RWTexture2D<float> distanceOut : register(u3);

[RootSignature("DescriptorTable(SRV(t0, numDescriptors=4), UAV(u0, numDescriptors=4))")]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    diffuseOut.GetDimensions(size.x, size.y);
    uint2 p = id.xy;
    if (any(p >= size)) return;
    float4 m = material[p];
    uint3 b = uint3(round(saturate(m.gba) * 255));
    uint2 oct = uint2(b.x | ((b.y & 15) << 8), (b.y >> 4) | (b.z << 4));
    float2 xy = float2(oct) * (2.0 / 4095.0) - 1;
    float3 n = float3(xy, 1 - abs(xy.x) - abs(xy.y));
    if (n.z < 0)
        n.xy = (1 - abs(n.yx)) * float2(xy.x < 0 ? -1 : 1, xy.y < 0 ? -1 : 1);
    diffuseOut[p] = float4(diffuse[p].rgb, 1);
    specularOut[p] = float4(specular[p].rgb, 1);
    normalOut[p] = float4(normalize(n), m.r);
    float d = hit[p].r;
    distanceOut[p] = isfinite(d) ? abs(d) : 0;
}
