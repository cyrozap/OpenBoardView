#include "FZFile.h"
#include "utils.h"
#include "pcbrepairffi.h"

#include <algorithm>
#include <iomanip>
#include <sstream>
#include <unordered_map>


/*
 * Creates fake points for outline using outermost pins plus some margin.
 */
#define OUTLINE_MARGIN 20
void FZFile::gen_outline() {
	// Determine board outline
	int minx =
	    std::min_element(pins.begin(), pins.end(), [](BRDPin a, BRDPin b) { return a.pos.x < b.pos.x; })->pos.x - OUTLINE_MARGIN;
	int maxx =
	    std::max_element(pins.begin(), pins.end(), [](BRDPin a, BRDPin b) { return a.pos.x < b.pos.x; })->pos.x + OUTLINE_MARGIN;
	int miny =
	    std::min_element(pins.begin(), pins.end(), [](BRDPin a, BRDPin b) { return a.pos.y < b.pos.y; })->pos.y - OUTLINE_MARGIN;
	int maxy =
	    std::max_element(pins.begin(), pins.end(), [](BRDPin a, BRDPin b) { return a.pos.y < b.pos.y; })->pos.y + OUTLINE_MARGIN;
	format.push_back({minx, miny});
	format.push_back({maxx, miny});
	format.push_back({maxx, maxy});
	format.push_back({minx, maxy});
	format.push_back({minx, miny});
}
#undef OUTLINE_MARGIN

/*
 * Updates element counts
 */
void FZFile::update_counts() {
	num_parts  = parts.size();
	num_pins   = pins.size();
	num_format = format.size();
	num_nails  = nails.size();
}

void FZFile::parse(std::vector<char> &buf) {
	// Call Rust FFI to parse the file
	PcbRepairContext* ctx = pcbrepair_new(reinterpret_cast<const uint8_t*>(buf.data()), buf.size());

	if (!ctx) {
		valid = false;
		error_msg = "Failed to parse FZ/CAE file via pcbrepairffi library";
		return;
	}

	valid = true;

	bool is_mm = pcbrepair_get_units_is_mm(ctx);
	float multiplier = is_mm ? 25.4f : 1.0f;

	// Process Parts
	size_t num_parts_ffi = pcbrepair_get_parts_count(ctx);
	parts.reserve(num_parts_ffi);
	std::unordered_map<std::string, int> parts_id;

	for (size_t i = 0; i < num_parts_ffi; ++i) {
		FFIPart ffi_part;
		if (pcbrepair_get_part(ctx, i, &ffi_part)) {
			BRDPart part;
			part.name = ffi_part.name;
			part.part_type = BRDPartType::SMD;

			switch(ffi_part.mounting_side) {
				case 0: part.mounting_side = BRDPartMountingSide::Top; break;
				case 1: part.mounting_side = BRDPartMountingSide::Bottom; break;
				case 2: part.mounting_side = BRDPartMountingSide::Both; break;
				default: part.mounting_side = BRDPartMountingSide::Top; break;
			}

			part.end_of_pins = 0;
			parts.push_back(part);
			parts_id[part.name] = parts.size();
		}
	}

	// Process Pins
	size_t num_pins_ffi = pcbrepair_get_pins_count(ctx);
	pins.reserve(num_pins_ffi);

	for (size_t i = 0; i < num_pins_ffi; ++i) {
		FFIPin ffi_pin;
		if (pcbrepair_get_pin(ctx, i, &ffi_pin)) {
			BRDPin pin;
			pin.net = ffi_pin.net;

			if (parts_id.find(ffi_pin.part) != parts_id.end()) {
				pin.part = parts_id.at(ffi_pin.part);
			} else {
				pin.part = 0; // Unknown part?
			}

			pin.snum = ffi_pin.snum;

			// use name field as pin name if snum is empty string or "0" (decimal zero as string)
			bool name_is_pin_position_id = strlen(pin.snum) <= 1 && (pin.snum[0] == '\0' or pin.snum[0] == '0');
			if (name_is_pin_position_id)
			{
				pin.name = ffi_pin.name;
			}

			pin.pos.x = ffi_pin.x * multiplier;
			pin.pos.y = ffi_pin.y * multiplier;
			pin.probe = ffi_pin.probe;

			double radius = ffi_pin.radius / 100.0;
			if (radius < 0.5f) radius = 0.5f;
			pin.radius = radius * multiplier;

			// Logic to set side based on part
			if (pin.part > 0) {
				switch (parts[pin.part - 1].mounting_side) {
					case BRDPartMountingSide::Top:    pin.side = BRDPinSide::Top;    break;
					case BRDPartMountingSide::Bottom: pin.side = BRDPinSide::Bottom; break;
					case BRDPartMountingSide::Both:   pin.side = BRDPinSide::Both;   break;
				}
			} else {
				pin.side = BRDPinSide::Top;
			}

			pins.push_back(pin);
		}
	}

	// Process Nails (Test Vias)
	size_t num_nails_ffi = pcbrepair_get_nails_count(ctx);
	nails.reserve(num_nails_ffi);

	for (size_t i = 0; i < num_nails_ffi; ++i) {
		FFINail ffi_nail;
		if (pcbrepair_get_nail(ctx, i, &ffi_nail)) {
			BRDNail nail;
			nail.net = ffi_nail.net;
			nail.pos.x = ffi_nail.x * multiplier;
			nail.pos.y = ffi_nail.y * multiplier;

			if (ffi_nail.side == 0)
				nail.side = BRDPartMountingSide::Top;
			else
				nail.side = BRDPartMountingSide::Bottom;

			nails.push_back(nail);
		}
	}

	// Process Description (Components)
	size_t num_comps_ffi = pcbrepair_get_components_count(ctx);
	partsDesc.reserve(num_comps_ffi);

	for (size_t i = 0; i < num_comps_ffi; ++i) {
		FFIPartDesc ffi_desc;
		if (pcbrepair_get_component(ctx, i, &ffi_desc)) {
			FZPartDesc pdesc;
			pdesc.partno = ffi_desc.partno;
			pdesc.description = ffi_desc.description;
			pdesc.quantity = ffi_desc.quantity;
			pdesc.partno2 = ffi_desc.partno2;

			for (size_t j = 0; j < ffi_desc.locations_len; ++j) {
				pdesc.locations.push_back(ffi_desc.locations[j]);
			}
			partsDesc.push_back(pdesc);
		}
	}

	for (auto &pdesc : partsDesc) {
		for (auto &partname : pdesc.locations) {
			auto iter = parts_id.find(partname);
			if (iter != parts_id.end()) { // Sometimes the desc part references stuff not in content part, ignore it
				parts.at(iter->second - 1).mfgcode = pdesc.description;
			}
		}
	}

	//	std::sort(pins.begin(), pins.end()); // sort vector by part num then pin num
	for (std::vector<int>::size_type i = 0; i < pins.size(); i++) {
		// update end_of_pins field
		if (pins[i].part > 0) parts[pins[i].part - 1].end_of_pins = i;
	}

	gen_outline();

	update_counts();

	// Don't free the Rust context--we need it for the string storage
}
