#pragma once

#include "BRDFileBase.h"
#include <array>
#include <cstdint>

struct FZPartDesc {
	std::string partno;
	std::string description;
	unsigned int quantity;
	std::vector<std::string> locations; // Actual component name in the boardview
	std::string partno2;
};

class FZFile : public BRDFileBase {
public:
	void parse(std::vector<char> &buf);

private:
	std::vector<FZPartDesc> partsDesc;

	void gen_outline();
	void update_counts();
};
