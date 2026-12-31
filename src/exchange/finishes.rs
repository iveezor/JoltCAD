//! Standard glTF material extensions. All optical extensions are optional,
//! preserving a complete metallic-roughness fallback for simpler readers.
use super::*;
use crate::{Alpha, Finish};

impl Export {
    pub(super) fn optical(&mut self, v: &mut Value, f: &Finish) -> Result<(), String> {
        f.validate()?;
        if f.strength > 0. {
            v["emissiveFactor"] = json!(f.emission.map(|c| c * f.strength.min(1.)));
            if let Some(t) = &f.emitter {
                v["emissiveTexture"] = json!({"index":self.image_id(t)?});
            }
            if f.strength > 1. {
                v["extensions"]["KHR_materials_emissive_strength"] =
                    json!({"emissiveStrength":f.strength});
            }
        }
        if f.alpha != Alpha::Opaque {
            v["pbrMetallicRoughness"]["baseColorFactor"][3] = json!(f.opacity);
            v["alphaMode"] = json!(if f.alpha == Alpha::Blend {
                "BLEND"
            } else {
                "MASK"
            });
            if f.cutout.is_some() {
                // Leaves, fences and cloth are seen from both sides.
                v["doubleSided"] = json!(true);
            }
            if f.alpha == Alpha::Mask {
                v["alphaCutoff"] = json!(f.cutoff);
            }
        }
        if f.ior != 1.5 {
            v["extensions"]["KHR_materials_ior"] = json!({"ior":f.ior});
        }
        if f.transmission > 0. {
            v["extensions"]["KHR_materials_transmission"] =
                json!({"transmissionFactor":f.transmission});
            if f.thickness > 0. {
                let mut volume = json!({"thicknessFactor":f.thickness,"attenuationColor":f.attenuation,"attenuationDistance":f.distance});
                if let Some(t) = &f.thickness_map {
                    volume["thicknessTexture"] = json!({"index":self.image_id(t)?});
                }
                v["extensions"]["KHR_materials_volume"] = volume;
            }
        }
        if f.anisotropy > 0. {
            let mut brush = json!({"anisotropyStrength":f.anisotropy,"anisotropyRotation":f.angle});
            if let Some(t) = &f.brush {
                brush["anisotropyTexture"] = json!({"index":self.image_id(t)?});
            }
            v["extensions"]["KHR_materials_anisotropy"] = brush;
        }
        if f.coat > 0. {
            let mut coat =
                json!({"clearcoatFactor":f.coat,"clearcoatRoughnessFactor":f.coat_rough});
            if let Some(t) = &f.coat_map {
                coat["clearcoatTexture"] = json!({"index":self.image_id(t)?});
            }
            if let Some(t) = &f.coat_normal {
                coat["clearcoatNormalTexture"] = json!({"index":self.image_id(t)?});
            }
            v["extensions"]["KHR_materials_clearcoat"] = coat;
        }
        if f.sheen != [0.; 3] {
            v["extensions"]["KHR_materials_sheen"] =
                json!({"sheenColorFactor":f.sheen,"sheenRoughnessFactor":f.sheen_rough});
        }
        if f.iridescence > 0. {
            v["extensions"]["KHR_materials_iridescence"] = json!({"iridescenceFactor":f.iridescence,
                "iridescenceThicknessMinimum":f.film_nm,"iridescenceThicknessMaximum":f.film_nm});
        }
        if f.membrane > 0. || f.scatter != [0.; 3] {
            v["extras"]["joltMedium"] = json!({"membrane":f.membrane,"scatteringLengthsMeters":f.scatter,"thicknessMeters":f.thickness});
        }
        if f.triplanar > 0. || f.flakes > 0. {
            v["extras"]["joltDetail"] =
                json!({"triplanar":f.triplanar,"flakes":f.flakes,"grain":f.grain});
        }
        Ok(())
    }
}
