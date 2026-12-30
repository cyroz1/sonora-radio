#include "backend/mpris.h"
#include "backend/upcoming.h"
#include <iostream>
int main(){
 radio::Mpris bus;
 auto players=bus.players();
 if(players.size()!=1)return 1;
 auto track=bus.read(bus.owner(players.front()));
 auto rows=readUpcoming(track.title);
 int n=0;
 for(auto& entry:rows)n+=!entry.empty();
 std::cout<<n<<" upcoming tracks matched live player\n";
 return n!=3;
}
